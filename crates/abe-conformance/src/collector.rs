//! Runtime Integration Conformance Contract (ABE-AUD-003 R1.0, AUD3-F13 / Issue #56).
//!
//! This module is the **write side** of runtime integration: it produces [`RuntimeEvent`]s
//! from real runtime interactions (ToolCall request/response correlation, capability/policy
//! results, errors and retries), and binds each event to a stable correlation ID
//! (`runtime_event_id`, `execution_id`, `tool_call_id`) with a trusted timestamp.
//!
//! The collector never claims enforcement without an active hook: features that are declared
//! but not actually enforced are reported as unenforced, never as enforced.

use std::collections::HashMap;

use abe_core::StableId;

use crate::events::{RuntimeEvent, RuntimeEventKind};
use crate::trace::{CollectionBatch, RuntimeEventCollector};
#[derive(Clone, Debug, PartialEq, Eq)]
enum ToolCallState {
    /// The ToolCall request has been dispatched but no response has arrived.
    Pending {
        execution_id: StableId,
        action_id: Option<StableId>,
        observed_at: String,
        begin_seq: u64,
    },
    /// The ToolCall completed successfully; a response event has been emitted.
    Completed { begin_seq: u64 },
    /// The ToolCall failed; an error event has been emitted.
    Failed { begin_seq: u64 },
}

/// Correlates ToolCall requests and responses into [`RuntimeEvent`]s.
///
/// The collector:
/// - Stamps each event with occurrence time (`event_time`) and observation time (`observed_at`);
/// - Assigns a monotonic `seq` within the execution;
/// - De-duplicates by `(execution_id, event_id)` via the underlying [`RuntimeEventCollector`];
/// - Correlates ToolCall responses to their pending requests via `tool_call_id`;
/// - Never emits a "completed" event for a ToolCall that was never requested;
/// - Never claims a feature is enforced unless an active hook produced the event.
pub struct ToolCallCollector {
    collector: RuntimeEventCollector,
    /// Keyed by the composite identity `(execution_id, tool_call_id)` so that a
    /// completion/failure from one execution can never resolve another execution's
    /// pending call, and a reused `tool_call_id` cannot overwrite a live entry.
    pending: HashMap<(StableId, StableId), ToolCallState>,
    next_seq: u64,
    /// Producer identity stamped on every event this collector originates
    /// (ABE-008 / AUD3-F14). `None` means the collector does not assert its
    /// origin and the events stay unverified for a consumer.
    producer: Option<StableId>,
}

impl Default for ToolCallCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolCallCollector {
    /// Construct a collector using the system clock.
    pub fn new() -> Self {
        Self {
            collector: RuntimeEventCollector::new(),
            pending: HashMap::new(),
            next_seq: 0,
            producer: None,
        }
    }

    /// Bind the producer identity stamped on every event this collector originates.
    ///
    /// The collector is the Runtime Adapter's write side: it observes a
    /// ToolCall and originates the event that describes it, so it is the
    /// component that may assert that origin. Without a binding the events
    /// carry `producer: None`, which is the honest "not asserted" state: a
    /// consumer must treat them as unverified (ABE-008 / AUD3-F14).
    ///
    /// The binding applies **only** to events this collector originates.
    /// Events drained from an external source keep the producer they arrived
    /// with — the collector never re-stamps someone else's event, because that
    /// would vouch for an origin it cannot attest.
    pub fn with_producer(mut self, producer: StableId) -> Self {
        self.producer = Some(producer);
        self
    }

    /// Set (or clear) the producer identity stamped on originated events.
    pub fn set_producer(&mut self, producer: Option<StableId>) {
        self.producer = producer;
    }

    /// Record that a ToolCall request was dispatched.
    ///
    /// Emits a [`RuntimeEventKind::ToolCall`] event with `kind = ToolCall` and returns
    /// the assigned sequence number. The call is tracked as pending until
    /// [`complete_tool_call`] or [`fail_tool_call`] is called with the same `tool_call_id`.
    ///
    /// Duplicate policy (deterministic, order-independent): a second `begin` for
    /// the same `(execution_id, tool_call_id)` while the call is live is
    /// **idempotently ignored** — it does not emit an event, does not replace the
    /// pending `action_id`/`observed_at`, and returns the sequence of the
    /// original begin. A duplicate begin after a terminal event is likewise
    /// ignored and returns the original begin sequence. This prevents a late or
    /// retried begin from overwriting live correlation state or creating an
    /// ambiguous second lifecycle for the same ToolCall.
    pub fn begin_tool_call(
        &mut self,
        execution_id: StableId,
        tool_call_id: StableId,
        action_id: Option<StableId>,
        event_time: impl Into<String>,
        observed_at: impl Into<String>,
    ) -> u64 {
        let key = (execution_id.clone(), tool_call_id.clone());
        if let Some(state) = self.pending.get(&key) {
            // Duplicate begin: never overwrite the live/original correlation.
            return match state {
                ToolCallState::Pending { begin_seq, .. }
                | ToolCallState::Completed { begin_seq }
                | ToolCallState::Failed { begin_seq } => *begin_seq,
            };
        }

        let seq = self.next_seq;
        self.next_seq += 1;

        let event = RuntimeEvent {
            event_id: tool_call_id.clone(),
            seq,
            kind: RuntimeEventKind::ToolCall,
            execution_id: execution_id.clone(),
            attempt_id: None,
            tool_call_id: Some(tool_call_id.clone()),
            event_time: event_time.into(),
            observed_at: observed_at.into(),
            persisted_at: None,
            clock_source: Some("system".to_string()),
            behavior_element_refs: Vec::new(),
            source_state: None,
            target_state: None,
            action_id: action_id.clone(),
            producer: self.producer.clone(),
        };

        self.pending.insert(
            key,
            ToolCallState::Pending {
                execution_id,
                action_id,
                observed_at: event.observed_at.clone(),
                begin_seq: seq,
            },
        );

        self.collector.collect_one(event);
        seq
    }

    /// Record that a ToolCall completed successfully.
    ///
    /// Emits a [`RuntimeEventKind::ToolCall`] event correlating to the pending request via
    /// `tool_call_id`. If no pending request exists for `tool_call_id`, the call is ignored
    /// (fail-closed: no completion event for an unknown request).
    pub fn complete_tool_call(
        &mut self,
        execution_id: StableId,
        tool_call_id: StableId,
        event_time: impl Into<String>,
        observed_at: impl Into<String>,
    ) -> Option<u64> {
        let key = (execution_id.clone(), tool_call_id.clone());
        let state = self.pending.get(&key)?;
        if matches!(
            state,
            ToolCallState::Completed { .. } | ToolCallState::Failed { .. }
        ) {
            return None; // already resolved — idempotent ignore
        }
        let begin_seq = match state {
            ToolCallState::Pending { begin_seq, .. } => *begin_seq,
            _ => return None,
        };
        let action_id = match state {
            ToolCallState::Pending { action_id, .. } => action_id.clone(),
            _ => None,
        };

        let seq = self.next_seq;
        self.next_seq += 1;

        let event = RuntimeEvent {
            event_id: StableId::new(format!("{tool_call_id}.completed")).ok()?,
            seq,
            kind: RuntimeEventKind::ToolCall,
            execution_id: execution_id.clone(),
            attempt_id: None,
            tool_call_id: Some(tool_call_id.clone()),
            event_time: event_time.into(),
            observed_at: observed_at.into(),
            persisted_at: None,
            clock_source: Some("system".to_string()),
            behavior_element_refs: Vec::new(),
            source_state: None,
            target_state: None,
            action_id,
            producer: self.producer.clone(),
        };

        self.pending
            .insert(key, ToolCallState::Completed { begin_seq });
        self.collector.collect_one(event);
        Some(seq)
    }

    /// Record that a ToolCall failed.
    ///
    /// Emits a [`RuntimeEventKind::ToolCall`] event correlating to the pending request via
    /// `tool_call_id`. If no pending request exists, the call is ignored.
    pub fn fail_tool_call(
        &mut self,
        execution_id: StableId,
        tool_call_id: StableId,
        error: &str,
        event_time: impl Into<String>,
        observed_at: impl Into<String>,
    ) -> Option<u64> {
        let key = (execution_id.clone(), tool_call_id.clone());
        let state = self.pending.get(&key)?;
        if matches!(
            state,
            ToolCallState::Completed { .. } | ToolCallState::Failed { .. }
        ) {
            return None;
        }
        let begin_seq = match state {
            ToolCallState::Pending { begin_seq, .. } => *begin_seq,
            _ => return None,
        };
        let action_id = match state {
            ToolCallState::Pending { action_id, .. } => action_id.clone(),
            _ => None,
        };

        let seq = self.next_seq;
        self.next_seq += 1;

        let mut behavior_element_refs = Vec::new();
        behavior_element_refs.push(format!("error:{error}"));

        let event = RuntimeEvent {
            event_id: StableId::new(format!("{tool_call_id}.failed")).ok()?,
            seq,
            kind: RuntimeEventKind::ToolCall,
            execution_id: execution_id.clone(),
            attempt_id: None,
            tool_call_id: Some(tool_call_id.clone()),
            event_time: event_time.into(),
            observed_at: observed_at.into(),
            persisted_at: None,
            clock_source: Some("system".to_string()),
            behavior_element_refs,
            source_state: None,
            target_state: None,
            action_id,
            producer: self.producer.clone(),
        };

        self.pending
            .insert(key, ToolCallState::Failed { begin_seq });
        self.collector.collect_one(event);
        Some(seq)
    }

    /// Record a capability check result for an execution.
    ///
    /// Emits an [`RuntimeEventKind::ToolCall`] event tagged with the capability check
    /// behavior element reference, binding the check to `execution_id` and `tool_call_id`.
    pub fn record_capability_check(
        &mut self,
        execution_id: StableId,
        tool_call_id: Option<StableId>,
        capability: &str,
        granted: bool,
        event_time: impl Into<String>,
        observed_at: impl Into<String>,
    ) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;

        let mut behavior_element_refs = Vec::new();
        behavior_element_refs.push(format!("capability:{capability}"));
        if !granted {
            behavior_element_refs.push("capability:denied".to_string());
        }

        let event = RuntimeEvent {
            event_id: StableId::new(format!("cap-{execution_id}-{capability}-{}", seq))
                .ok()
                .unwrap_or_else(|| StableId::new(format!("cap-{execution_id}-{seq}")).unwrap()),
            seq,
            kind: RuntimeEventKind::ToolCall,
            execution_id,
            attempt_id: None,
            tool_call_id,
            event_time: event_time.into(),
            observed_at: observed_at.into(),
            persisted_at: None,
            clock_source: Some("system".to_string()),
            behavior_element_refs,
            source_state: None,
            target_state: None,
            action_id: None,
            producer: self.producer.clone(),
        };

        self.collector.collect_one(event);
        seq
    }

    /// Record a policy result for an execution.
    pub fn record_policy_result(
        &mut self,
        execution_id: StableId,
        tool_call_id: Option<StableId>,
        policy: &str,
        allowed: bool,
        event_time: impl Into<String>,
        observed_at: impl Into<String>,
    ) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;

        let mut behavior_element_refs = Vec::new();
        behavior_element_refs.push(format!("policy:{policy}"));
        if !allowed {
            behavior_element_refs.push("policy:denied".to_string());
        }

        let event = RuntimeEvent {
            event_id: StableId::new(format!("pol-{execution_id}-{policy}-{}", seq))
                .ok()
                .unwrap_or_else(|| StableId::new(format!("pol-{execution_id}-{seq}")).unwrap()),
            seq,
            kind: RuntimeEventKind::ToolCall,
            execution_id,
            attempt_id: None,
            tool_call_id,
            event_time: event_time.into(),
            observed_at: observed_at.into(),
            persisted_at: None,
            clock_source: Some("system".to_string()),
            behavior_element_refs,
            source_state: None,
            target_state: None,
            action_id: None,
            producer: self.producer.clone(),
        };

        self.collector.collect_one(event);
        seq
    }

    /// Return the collected events (after de-duplication, in arrival order).
    pub fn collected(&self) -> &[crate::trace::CollectedEvent] {
        self.collector.collected()
    }

    /// Return the collection-layer diagnostics.
    pub fn diagnostics(&self) -> &[abe_diagnostics::Diagnostic] {
        self.collector.diagnostics()
    }

    /// Return the IDs of pending (unresolved) ToolCalls.
    pub fn pending_tool_calls(&self) -> Vec<StableId> {
        self.pending
            .iter()
            .filter_map(|((_execution_id, tool_call_id), state)| {
                if matches!(state, ToolCallState::Pending { .. }) {
                    Some(tool_call_id.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    /// Drain events from a [`RuntimeEventSource`] into the collector.
    pub fn collect_from_source(
        &mut self,
        source: &mut dyn crate::trace::RuntimeEventSource,
    ) -> CollectionBatch {
        self.collector.collect(source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn test_execution_id() -> StableId {
        StableId::new("exec-test-001").unwrap()
    }

    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn test_tool_call_id() -> StableId {
        StableId::new("tc-001").unwrap()
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn begin_tool_call_emits_event_and_tracks_pending() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();
        let tc = test_tool_call_id();

        let seq = collector.begin_tool_call(
            exec.clone(),
            tc.clone(),
            Some(StableId::new("act-001").unwrap()),
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );

        assert_eq!(seq, 0);
        assert_eq!(collector.pending_tool_calls(), vec![tc.clone()]);
        assert_eq!(collector.collected().len(), 1);
        let ev = &collector.collected()[0].event;
        assert_eq!(ev.kind, RuntimeEventKind::ToolCall);
        assert_eq!(ev.tool_call_id.as_ref().map(|s| s.as_str()), Some("tc-001"));
        assert_eq!(ev.action_id.as_ref().map(|s| s.as_str()), Some("act-001"));
        assert_eq!(ev.execution_id, exec);
    }

    #[test]
    fn complete_tool_call_resolves_pending() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();
        let tc = test_tool_call_id();

        collector.begin_tool_call(
            exec.clone(),
            tc.clone(),
            None,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        let seq = collector.complete_tool_call(
            exec.clone(),
            tc.clone(),
            "2026-12-07T10:00:01Z",
            "2026-12-07T10:00:01Z",
        );

        assert_eq!(seq, Some(1));
        assert!(collector.pending_tool_calls().is_empty());
        assert_eq!(collector.collected().len(), 2);
        let ev = &collector.collected()[1].event;
        assert_eq!(ev.tool_call_id.as_ref().map(|s| s.as_str()), Some("tc-001"));
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn complete_unknown_tool_call_is_ignored() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();

        let result = collector.complete_tool_call(
            exec,
            StableId::new("tc-nonexistent").unwrap(),
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:01Z",
        );

        assert_eq!(result, None);
        assert_eq!(collector.collected().len(), 0);
    }

    #[test]
    fn duplicate_complete_is_idempotent() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();
        let tc = test_tool_call_id();

        collector.begin_tool_call(
            exec.clone(),
            tc.clone(),
            None,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        collector.complete_tool_call(
            exec.clone(),
            tc.clone(),
            "2026-12-07T10:00:01Z",
            "2026-12-07T10:00:01Z",
        );
        let second =
            collector.complete_tool_call(exec, tc, "2026-12-07T10:00:02Z", "2026-12-07T10:00:02Z");

        assert_eq!(second, None); // already resolved
        assert_eq!(collector.collected().len(), 2); // no duplicate event
    }

    #[test]
    fn fail_tool_call_resolves_pending() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();
        let tc = test_tool_call_id();

        collector.begin_tool_call(
            exec.clone(),
            tc.clone(),
            None,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        let seq = collector.fail_tool_call(
            exec.clone(),
            tc.clone(),
            "capability_denied",
            "2026-12-07T10:00:01Z",
            "2026-12-07T10:00:01Z",
        );

        assert_eq!(seq, Some(1));
        assert!(collector.pending_tool_calls().is_empty());
        let ev = &collector.collected()[1].event;
        assert!(ev
            .behavior_element_refs
            .iter()
            .any(|r| r == "error:capability_denied"));
    }

    #[test]
    fn capability_check_emits_event_with_refs() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();

        collector.record_capability_check(
            exec.clone(),
            Some(test_tool_call_id()),
            "file_write",
            true,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );

        assert_eq!(collector.collected().len(), 1);
        let ev = &collector.collected()[0].event;
        assert!(ev
            .behavior_element_refs
            .iter()
            .any(|r| r == "capability:file_write"));
        assert!(!ev
            .behavior_element_refs
            .iter()
            .any(|r| r == "capability:denied"));
    }

    #[test]
    fn capability_check_denied_marks_denied_ref() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();

        collector.record_capability_check(
            exec,
            None,
            "file_write",
            false,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );

        let ev = &collector.collected()[0].event;
        assert!(ev
            .behavior_element_refs
            .iter()
            .any(|r| r == "capability:denied"));
    }

    #[test]
    fn seq_is_monotonic_within_execution() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();

        collector.begin_tool_call(
            exec.clone(),
            test_tool_call_id(),
            None,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        collector.record_capability_check(
            exec.clone(),
            None,
            "cap-a",
            true,
            "2026-12-07T10:00:01Z",
            "2026-12-07T10:00:01Z",
        );
        collector.record_policy_result(
            exec.clone(),
            None,
            "pol-a",
            true,
            "2026-12-07T10:00:02Z",
            "2026-12-07T10:00:02Z",
        );

        let seqs: Vec<u64> = collector.collected().iter().map(|c| c.event.seq).collect();
        assert_eq!(seqs, vec![0, 1, 2]);
    }

    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn test_execution_id_b() -> StableId {
        StableId::new("exec-test-002").unwrap()
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn cross_execution_complete_is_rejected_and_keeps_original_pending() {
        let mut collector = ToolCallCollector::new();
        let exec_a = test_execution_id();
        let exec_b = test_execution_id_b();
        let tc = test_tool_call_id();

        collector.begin_tool_call(
            exec_a.clone(),
            tc.clone(),
            None,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        let before = collector.collected().len();

        let rejected = collector.complete_tool_call(
            exec_b.clone(),
            tc.clone(),
            "2026-12-07T10:00:01Z",
            "2026-12-07T10:00:01Z",
        );

        assert_eq!(
            rejected, None,
            "cross-execution completion must be rejected"
        );
        assert_eq!(
            collector.collected().len(),
            before,
            "no terminal event may be emitted"
        );
        assert!(
            collector.pending_tool_calls().contains(&tc),
            "original execution A must remain pending"
        );

        // The correct execution still resolves, and the event keeps A's identity.
        let ok = collector.complete_tool_call(
            exec_a.clone(),
            tc.clone(),
            "2026-12-07T10:00:02Z",
            "2026-12-07T10:00:02Z",
        );
        assert!(ok.is_some());
        let ev = &collector
            .collected()
            .last()
            .expect("completion event")
            .event;
        assert_eq!(ev.execution_id, exec_a);
        assert_eq!(ev.tool_call_id.as_ref().map(|s| s.as_str()), Some("tc-001"));
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn cross_execution_fail_is_rejected_and_keeps_original_pending() {
        let mut collector = ToolCallCollector::new();
        let exec_a = test_execution_id();
        let exec_b = test_execution_id_b();
        let tc = test_tool_call_id();

        collector.begin_tool_call(
            exec_a.clone(),
            tc.clone(),
            None,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        let before = collector.collected().len();

        let rejected = collector.fail_tool_call(
            exec_b.clone(),
            tc.clone(),
            "wrong_execution",
            "2026-12-07T10:00:01Z",
            "2026-12-07T10:00:01Z",
        );

        assert_eq!(rejected, None, "cross-execution failure must be rejected");
        assert_eq!(
            collector.collected().len(),
            before,
            "no terminal event may be emitted"
        );
        assert!(collector.pending_tool_calls().contains(&tc));

        let ok = collector.fail_tool_call(
            exec_a.clone(),
            tc.clone(),
            "capability_denied",
            "2026-12-07T10:00:02Z",
            "2026-12-07T10:00:02Z",
        );
        assert!(ok.is_some());
        let ev = &collector.collected().last().expect("failure event").event;
        assert_eq!(ev.execution_id, exec_a);
        assert!(ev
            .behavior_element_refs
            .iter()
            .any(|r| r == "error:capability_denied"));
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn reused_tool_call_id_across_executions_does_not_overwrite_or_cross_resolve() {
        let mut collector = ToolCallCollector::new();
        let exec_a = test_execution_id();
        let exec_b = test_execution_id_b();
        let tc = test_tool_call_id();

        collector.begin_tool_call(
            exec_a.clone(),
            tc.clone(),
            None,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        collector.begin_tool_call(
            exec_b.clone(),
            tc.clone(),
            None,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        assert_eq!(collector.collected().len(), 2);

        // Resolving A must not resolve B, and B must remain independently resolvable.
        assert!(collector
            .complete_tool_call(
                exec_a.clone(),
                tc.clone(),
                "2026-12-07T10:00:01Z",
                "2026-12-07T10:00:01Z"
            )
            .is_some());
        assert!(
            collector.pending_tool_calls().contains(&tc),
            "execution B must still be pending after A completed"
        );

        assert!(collector
            .complete_tool_call(
                exec_b.clone(),
                tc.clone(),
                "2026-12-07T10:00:02Z",
                "2026-12-07T10:00:02Z"
            )
            .is_some());
        let ev = &collector
            .collected()
            .last()
            .expect("B completion event")
            .event;
        assert_eq!(ev.execution_id, exec_b);
        assert_eq!(ev.tool_call_id.as_ref().map(|s| s.as_str()), Some("tc-001"));
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn repeated_terminal_events_are_idempotent_for_both_paths() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();
        let tc = test_tool_call_id();

        collector.begin_tool_call(
            exec.clone(),
            tc.clone(),
            None,
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        assert!(collector
            .complete_tool_call(
                exec.clone(),
                tc.clone(),
                "2026-12-07T10:00:01Z",
                "2026-12-07T10:00:01Z"
            )
            .is_some());
        let after_first = collector.collected().len();

        // Duplicate completion and subsequent failure must emit nothing.
        assert_eq!(
            collector.complete_tool_call(
                exec.clone(),
                tc.clone(),
                "2026-12-07T10:00:03Z",
                "2026-12-07T10:00:03Z"
            ),
            None
        );
        assert_eq!(
            collector.fail_tool_call(
                exec.clone(),
                tc.clone(),
                "too_late",
                "2026-12-07T10:00:04Z",
                "2026-12-07T10:00:04Z"
            ),
            None
        );
        assert_eq!(collector.collected().len(), after_first);

        // A call that failed first cannot later be completed.
        let tc2 = StableId::new("tc-002").unwrap();
        collector.begin_tool_call(
            exec.clone(),
            tc2.clone(),
            None,
            "2026-12-07T10:00:10Z",
            "2026-12-07T10:00:10Z",
        );
        assert!(collector
            .fail_tool_call(
                exec.clone(),
                tc2.clone(),
                "boom",
                "2026-12-07T10:00:11Z",
                "2026-12-07T10:00:11Z"
            )
            .is_some());
        let after_fail = collector.collected().len();
        assert_eq!(
            collector.complete_tool_call(
                exec.clone(),
                tc2.clone(),
                "2026-12-07T10:00:12Z",
                "2026-12-07T10:00:12Z"
            ),
            None
        );
        assert_eq!(collector.collected().len(), after_fail);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn duplicate_begin_while_pending_is_idempotent_and_preserves_original_action() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();
        let tc = test_tool_call_id();
        let act_a = StableId::new("act-original").unwrap();
        let act_b = StableId::new("act-duplicate").unwrap();

        let first = collector.begin_tool_call(
            exec.clone(),
            tc.clone(),
            Some(act_a),
            "2026-12-07T10:00:00Z",
            "2026-12-07T10:00:00Z",
        );
        let duplicate = collector.begin_tool_call(
            exec.clone(),
            tc.clone(),
            Some(act_b),
            "2026-12-07T10:01:00Z",
            "2026-12-07T10:01:00Z",
        );

        assert_eq!(first, 0);
        assert_eq!(
            duplicate, first,
            "a duplicate begin must return the original begin sequence"
        );
        assert_eq!(
            collector.collected().len(),
            1,
            "a duplicate begin must not emit an event"
        );

        assert!(collector
            .complete_tool_call(
                exec.clone(),
                tc.clone(),
                "2026-12-07T10:02:00Z",
                "2026-12-07T10:02:00Z"
            )
            .is_some());
        let ev = &collector
            .collected()
            .last()
            .expect("completion event")
            .event;
        assert_eq!(
            ev.action_id.as_ref().map(|s| s.as_str()),
            Some("act-original"),
            "a duplicate begin must not overwrite the original action"
        );
        assert_eq!(ev.execution_id, exec);
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn duplicate_begin_after_terminal_is_idempotent_and_does_not_resurrect() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();
        let tc = test_tool_call_id();

        assert_eq!(
            collector.begin_tool_call(
                exec.clone(),
                tc.clone(),
                Some(StableId::new("act-original").unwrap()),
                "2026-12-07T10:00:00Z",
                "2026-12-07T10:00:00Z"
            ),
            0
        );
        assert!(collector
            .complete_tool_call(
                exec.clone(),
                tc.clone(),
                "2026-12-07T10:01:00Z",
                "2026-12-07T10:01:00Z"
            )
            .is_some());
        let after_complete = collector.collected().len();

        let duplicate = collector.begin_tool_call(
            exec.clone(),
            tc.clone(),
            Some(StableId::new("act-late").unwrap()),
            "2026-12-07T10:05:00Z",
            "2026-12-07T10:05:00Z",
        );
        assert_eq!(
            duplicate, 0,
            "a duplicate begin after a terminal event must return the original begin sequence"
        );
        assert_eq!(
            collector.collected().len(),
            after_complete,
            "a duplicate begin after a terminal event must not emit"
        );

        // The call stays terminal; a late failure must not create a second,
        // ambiguous terminal event.
        assert_eq!(
            collector.fail_tool_call(
                exec.clone(),
                tc.clone(),
                "late_failure",
                "2026-12-07T10:06:00Z",
                "2026-12-07T10:06:00Z"
            ),
            None
        );
        assert_eq!(collector.collected().len(), after_complete);
        assert!(collector.pending_tool_calls().is_empty());
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn duplicate_begin_in_one_execution_does_not_affect_cross_execution_reuse() {
        let mut collector = ToolCallCollector::new();
        let exec_a = test_execution_id();
        let exec_b = test_execution_id_b();
        let tc = test_tool_call_id();

        assert_eq!(
            collector.begin_tool_call(
                exec_a.clone(),
                tc.clone(),
                Some(StableId::new("act-a").unwrap()),
                "2026-12-07T10:00:00Z",
                "2026-12-07T10:00:00Z"
            ),
            0
        );
        assert_eq!(
            collector.begin_tool_call(
                exec_b.clone(),
                tc.clone(),
                Some(StableId::new("act-b").unwrap()),
                "2026-12-07T10:00:00Z",
                "2026-12-07T10:00:00Z"
            ),
            1
        );

        // Duplicate begin in A must not alter B's independent pending entry.
        assert_eq!(
            collector.begin_tool_call(
                exec_a.clone(),
                tc.clone(),
                Some(StableId::new("act-a2").unwrap()),
                "2026-12-07T10:02:00Z",
                "2026-12-07T10:02:00Z"
            ),
            0
        );
        assert!(collector
            .complete_tool_call(
                exec_b.clone(),
                tc.clone(),
                "2026-12-07T10:03:00Z",
                "2026-12-07T10:03:00Z"
            )
            .is_some());
        assert!(
            collector.pending_tool_calls().contains(&tc),
            "execution A must remain pending after B completed"
        );
        assert!(collector
            .complete_tool_call(
                exec_a.clone(),
                tc.clone(),
                "2026-12-07T10:04:00Z",
                "2026-12-07T10:04:00Z"
            )
            .is_some());
    }

    /// AUD3-F14: producer/source binding is representable and survives collection
    /// and duplicate rejection; a missing producer stays `None` and is omitted
    /// from the JSON form (wire format not weakened).
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn producer_is_bound_and_survives_collection_and_dedup() {
        use crate::trace::RuntimeEventCollector;

        let base = || RuntimeEvent {
            event_id: StableId::new("ev-prod").unwrap(),
            seq: 1,
            kind: RuntimeEventKind::ToolCall,
            execution_id: test_execution_id(),
            attempt_id: None,
            tool_call_id: None,
            event_time: "2026-12-20T00:00:00Z".to_string(),
            observed_at: "2026-12-20T00:00:00Z".to_string(),
            persisted_at: None,
            clock_source: Some("system".to_string()),
            behavior_element_refs: Vec::new(),
            source_state: None,
            target_state: None,
            action_id: None,
            producer: Some(StableId::new("rt:adapter").unwrap()),
        };

        let mut rc = RuntimeEventCollector::new();
        assert!(rc.collect_one(base()));

        // duplicate event_id from a DIFFERENT producer must be rejected and must
        // not overwrite the originally bound producer (provenance stays honest)
        let mut spoof = base();
        spoof.producer = Some(StableId::new("rt:INTRUDER").unwrap());
        assert!(!rc.collect_one(spoof));

        let collected = rc.collected();
        assert_eq!(collected.len(), 1);
        assert_eq!(
            collected[0]
                .event
                .producer
                .as_ref()
                .map(ToString::to_string)
                .as_deref(),
            Some("rt:adapter"),
            "producer must remain the originally bound one, not the spoof"
        );

        // backward compat: producer None round-trips as None and is omitted from JSON
        let mut none_prod = base();
        none_prod.producer = None;
        let json = serde_json::to_string(&none_prod).expect("serialize");
        assert!(
            !json.contains("\"producer\""),
            "None producer must be omitted from the wire form: {json}"
        );
        let back: RuntimeEvent = serde_json::from_str(&json).expect("deserialize");
        assert!(
            back.producer.is_none(),
            "producer=None must survive round-trip"
        );
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn provenance_chain_threads_runtime_event_producer() {
        let make_event = |producer: Option<&str>| RuntimeEvent {
            event_id: StableId::new("evt-e2e").unwrap(),
            seq: 1,
            kind: RuntimeEventKind::ToolCall,
            execution_id: StableId::new("exe-e2e").unwrap(),
            attempt_id: None,
            tool_call_id: Some(StableId::new("tc-e2e").unwrap()),
            event_time: "2026-12-20T00:00:00Z".to_string(),
            observed_at: "2026-12-20T00:00:00Z".to_string(),
            persisted_at: None,
            clock_source: Some("system".to_string()),
            behavior_element_refs: Vec::new(),
            source_state: None,
            target_state: None,
            action_id: None,
            producer: producer.map(|s| StableId::new(s).unwrap()),
        };
        let evt = make_event(Some("rt:adapter"));
        let p = evt.producer.as_ref().map(ToString::to_string);
        let chain = crate::ProvenanceChain::from_runtime_stages(crate::ChainStageIds {
            ir_element_id: "ir-1".to_string(),
            contract_id: "contract-1".to_string(),
            binding_contract_id: "binding-1".to_string(),
            tool_call_id: "tc-e2e".to_string(),
            runtime_event_id: "evt-e2e".to_string(),
            evidence_id: "ev-1".to_string(),
            verification_ref: "verify-1".to_string(),
            report_id: "report-1".to_string(),
            tool_call_producer: Some("rt:adapter".to_string()),
            runtime_event_producer: p.clone(),
        });
        assert_eq!(chain.verdict(), crate::ChainVerdict::Verified);
        assert!(chain.is_fully_verified());

        let unbound = make_event(None);
        let p2 = unbound.producer.as_ref().map(ToString::to_string);
        let chain2 = crate::ProvenanceChain::from_runtime_stages(crate::ChainStageIds {
            ir_element_id: "ir-1".to_string(),
            contract_id: "contract-1".to_string(),
            binding_contract_id: "binding-1".to_string(),
            tool_call_id: "tc-e2e".to_string(),
            runtime_event_id: "evt-e2e".to_string(),
            evidence_id: "ev-1".to_string(),
            verification_ref: "verify-1".to_string(),
            report_id: "report-1".to_string(),
            tool_call_producer: Some("rt:adapter".to_string()),
            runtime_event_producer: p2.clone(),
        });
        assert_ne!(chain2.verdict(), crate::ChainVerdict::Verified);
        assert_eq!(chain2.verdict(), crate::ChainVerdict::PartiallyVerified);
    }

    /// P1-04: an unavailable collection clock must not be faked as the Unix
    /// epoch; collected_at must stay empty (unavailable) instead.
    #[test]
    fn collected_at_is_empty_when_collection_clock_is_unavailable() {
        let mut collector = RuntimeEventCollector::with_clock(|| String::new());
        let event = test_event();
        assert!(collector.collect_one(event));
        assert_eq!(collector.collected()[0].collected_at, "");
    }

    /// P1-04: under a working clock, collected_at must be a parseable RFC 3339
    /// stamp and never the faked Unix epoch.
    #[test]
    fn collected_at_is_a_real_stamp_under_working_clock() {
        let mut collector = RuntimeEventCollector::new();
        let event = test_event();
        assert!(collector.collect_one(event));
        let stamp = &collector.collected()[0].collected_at;
        assert_ne!(stamp, "1970-01-01T00:00:00Z");
        assert!(
            crate::timeline::parse_rfc3339_utc(stamp).is_some(),
            "collected_at must parse as RFC 3339, got {stamp}"
        );
    }

    fn test_event() -> RuntimeEvent {
        RuntimeEvent {
            event_id: StableId::new("ev-clock").unwrap(),
            seq: 0,
            kind: RuntimeEventKind::ToolCall,
            execution_id: test_execution_id(),
            attempt_id: None,
            tool_call_id: Some(test_tool_call_id()),
            event_time: "2026-12-20T00:00:00Z".to_string(),
            observed_at: "2026-12-20T00:00:00Z".to_string(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: Vec::new(),
            source_state: None,
            target_state: None,
            action_id: None,
            producer: None,
        }
    }

    /// P1-03 / multi-ToolCall correlation: two ToolCalls in the same execution
    /// resolve independently; a completion/failure for one tool_call_id never
    /// cross-resolves another, and every emitted event carries its own
    /// execution_id / tool_call_id so the provenance chain can bind them.
    #[test]
    fn multi_tool_call_resolves_independently_within_one_execution() {
        let mut collector = ToolCallCollector::new();
        let exec = test_execution_id();
        let tc_a = StableId::new("tc-multi-a").unwrap();
        let tc_b = StableId::new("tc-multi-b").unwrap();
        let act_a = StableId::new("act-multi-a").unwrap();
        let act_b = StableId::new("act-multi-b").unwrap();

        collector.begin_tool_call(
            exec.clone(),
            tc_a.clone(),
            Some(act_a.clone()),
            "2026-12-20T00:00:00Z",
            "2026-12-20T00:00:00Z",
        );
        collector.begin_tool_call(
            exec.clone(),
            tc_b.clone(),
            Some(act_b.clone()),
            "2026-12-20T00:00:01Z",
            "2026-12-20T00:00:01Z",
        );
        let pending = collector.pending_tool_calls();
        assert_eq!(pending.len(), 2, "both tool calls are pending");
        assert!(pending.contains(&tc_a));
        assert!(pending.contains(&tc_b));

        // Completing tc_a must not resolve tc_b.
        collector
            .complete_tool_call(
                exec.clone(),
                tc_a.clone(),
                "2026-12-20T00:00:02Z",
                "2026-12-20T00:00:02Z",
            )
            .expect("tc_a completes");
        assert!(
            collector.pending_tool_calls().contains(&tc_b),
            "tc_b stays pending"
        );
        assert!(
            !collector.pending_tool_calls().contains(&tc_a),
            "tc_a resolved"
        );

        // Failing tc_b resolves it independently.
        collector
            .fail_tool_call(
                exec.clone(),
                tc_b.clone(),
                "capability_denied",
                "2026-12-20T00:00:03Z",
                "2026-12-20T00:00:03Z",
            )
            .expect("tc_b fails");
        assert!(collector.pending_tool_calls().is_empty());

        // Every emitted event carries its own execution_id / tool_call_id.
        let events: Vec<_> = collector
            .collected()
            .iter()
            .map(|c| c.event.clone())
            .collect();
        let a_events: Vec<_> = events
            .iter()
            .filter(|e| e.tool_call_id.as_ref() == Some(&tc_a))
            .collect();
        let b_events: Vec<_> = events
            .iter()
            .filter(|e| e.tool_call_id.as_ref() == Some(&tc_b))
            .collect();
        assert_eq!(a_events.len(), 2, "tc_a: begin + complete");
        assert_eq!(b_events.len(), 2, "tc_b: begin + fail");
        for ev in &a_events {
            assert_eq!(ev.execution_id, exec);
            assert_eq!(
                ev.action_id.as_ref().map(|s| s.as_str()),
                Some("act-multi-a")
            );
        }
        for ev in &b_events {
            assert_eq!(ev.execution_id, exec);
            assert_eq!(
                ev.action_id.as_ref().map(|s| s.as_str()),
                Some("act-multi-b")
            );
        }
        assert!(
            b_events.iter().any(|ev| {
                ev.behavior_element_refs
                    .iter()
                    .any(|r| r == "error:capability_denied")
            }),
            "tc_b failure event must carry the denial ref"
        );
    }
}

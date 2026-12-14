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
    },
    /// The ToolCall completed successfully; a response event has been emitted.
    Completed,
    /// The ToolCall failed; an error event has been emitted.
    Failed,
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
        }
    }

    /// Record that a ToolCall request was dispatched.
    ///
    /// Emits a [`RuntimeEventKind::ToolCall`] event with `kind = ToolCall` and returns
    /// the assigned sequence number. The call is tracked as pending until
    /// [`complete_tool_call`] or [`fail_tool_call`] is called with the same `tool_call_id`.
    pub fn begin_tool_call(
        &mut self,
        execution_id: StableId,
        tool_call_id: StableId,
        action_id: Option<StableId>,
        event_time: impl Into<String>,
        observed_at: impl Into<String>,
    ) -> u64 {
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
        };

        self.pending.insert(
            (execution_id.clone(), tool_call_id.clone()),
            ToolCallState::Pending {
                execution_id,
                action_id,
                observed_at: event.observed_at.clone(),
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
        let state = self
            .pending
            .get(&(execution_id.clone(), tool_call_id.clone()))?;
        if matches!(state, ToolCallState::Completed | ToolCallState::Failed) {
            return None; // already resolved — idempotent ignore
        }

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
            action_id: match state {
                ToolCallState::Pending { action_id, .. } => action_id.clone(),
                _ => None,
            },
        };

        self.pending.insert(
            (execution_id.clone(), tool_call_id.clone()),
            ToolCallState::Completed,
        );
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
        let state = self
            .pending
            .get(&(execution_id.clone(), tool_call_id.clone()))?;
        if matches!(state, ToolCallState::Completed | ToolCallState::Failed) {
            return None;
        }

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
            action_id: match state {
                ToolCallState::Pending { action_id, .. } => action_id.clone(),
                _ => None,
            },
        };

        self.pending.insert(
            (execution_id.clone(), tool_call_id.clone()),
            ToolCallState::Failed,
        );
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

    fn test_execution_id() -> StableId {
        StableId::new("exec-test-001").unwrap()
    }

    fn test_tool_call_id() -> StableId {
        StableId::new("tc-001").unwrap()
    }

    #[test]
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

    fn test_execution_id_b() -> StableId {
        StableId::new("exec-test-002").unwrap()
    }

    #[test]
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
}

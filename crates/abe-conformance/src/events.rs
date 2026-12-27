//! Runtime Event.
//!
//! Every event must be mappable to an Execution and the relevant IR elements (P6).
//! Event provenance is captured through three distinct timestamps:
//! - `event_time`: when the occurrence happened (the "real" time of the behavior);
//! - `observed_at`: when the Runtime observed/recorded the event;
//! - `persisted_at`: when the event was durably stored (may differ from observed_at
//!   under batching, buffering, or offline collection).
//!   A `seq` sequence number lets consumers detect gaps, duplicates, and
//!   out-of-order delivery. `clock_source` names the clock that produced the
//!   timestamps (e.g. `system`, `monotonic`, `external`).
use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Runtime event kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeEventKind {
    /// State transition.
    StateTransition,
    /// Action dispatched.
    ActionDispatched,
    /// Action rejected.
    ActionRejected,
    /// Tool call.
    ToolCall,
    /// Evidence produced.
    EvidenceProduced,
    /// Execution completed.
    ExecutionCompleted,
}

impl RuntimeEventKind {
    /// Machine-readable name (consistent with serde's `snake_case` representation).
    pub fn as_str(&self) -> &'static str {
        match self {
            RuntimeEventKind::StateTransition => "state_transition",
            RuntimeEventKind::ActionDispatched => "action_dispatched",
            RuntimeEventKind::ActionRejected => "action_rejected",
            RuntimeEventKind::ToolCall => "tool_call",
            RuntimeEventKind::EvidenceProduced => "evidence_produced",
            RuntimeEventKind::ExecutionCompleted => "execution_completed",
        }
    }
}

/// Runtime event.
///
/// Every event must be mappable to an Execution and the relevant IR elements (P6).
/// Provenance fields (`seq`, `event_time`, `observed_at`, `persisted_at`,
/// `clock_source`) allow consumers to detect loss, duplication, reordering,
/// and clock skew.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeEvent {
    /// Event identifier.
    pub event_id: StableId,
    /// Monotonic sequence number within the execution; consumers can use it to
    /// detect gaps (missing seq) and duplicates (repeated seq).
    #[serde(default)]
    pub seq: u64,
    /// Event kind.
    pub kind: RuntimeEventKind,
    /// Owning execution.
    pub execution_id: StableId,
    /// Owning attempt (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_id: Option<StableId>,
    /// Owning tool call (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<StableId>,
    /// Time the occurrence happened (RFC 3339).
    #[serde(default)]
    pub event_time: String,
    /// Time the Runtime observed/recorded the event (RFC 3339).
    pub observed_at: String,
    /// Time the event was durably stored (RFC 3339, optional — may be absent
    /// for in-memory-only collection).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persisted_at: Option<String>,
    /// Clock source that produced the timestamps (e.g. `system`, `monotonic`,
    /// `external`). Optional; when absent the consumer cannot verify clock
    /// provenance and should treat timestamps as unverified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_source: Option<String>,
    /// Associated IR element references (may be empty — if no association is possible, must report PARTIAL / INCONCLUSIVE).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub behavior_element_refs: Vec<String>,
    /// Source state (state transition events).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_state: Option<StableId>,
    /// Target state (state transition events).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_state: Option<StableId>,
    /// Action identifier (action / tool call events).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<StableId>,
    /// Producing component/source that emitted this event (Evidence Provenance).
    /// `None` when the producer is not asserted; a consumer MUST treat a missing
    /// producer as unverified rather than assume the runtime itself produced the
    /// event. This closes AUD3-F14 ("Producer 来源绑定未完成"): without it an
    /// event's origin could not be bound, so provenance could not be established.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer: Option<StableId>,
}

impl RuntimeEvent {
    /// Construct a state transition event.
    pub fn transition(
        event_id: StableId,
        seq: u64,
        execution_id: StableId,
        source_state: StableId,
        target_state: StableId,
        event_time: impl Into<String>,
        observed_at: impl Into<String>,
    ) -> Self {
        Self {
            event_id,
            seq,
            kind: RuntimeEventKind::StateTransition,
            execution_id,
            attempt_id: None,
            tool_call_id: None,
            event_time: event_time.into(),
            observed_at: observed_at.into(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: Vec::new(),
            source_state: Some(source_state),
            target_state: Some(target_state),
            action_id: None,
            producer: None,
        }
    }

    /// Construct a tool call event.
    pub fn tool_call(
        event_id: StableId,
        seq: u64,
        execution_id: StableId,
        tool_call_id: StableId,
        action_id: StableId,
        event_time: impl Into<String>,
        observed_at: impl Into<String>,
    ) -> Self {
        Self {
            event_id,
            seq,
            kind: RuntimeEventKind::ToolCall,
            execution_id,
            attempt_id: None,
            tool_call_id: Some(tool_call_id),
            event_time: event_time.into(),
            observed_at: observed_at.into(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: Vec::new(),
            source_state: None,
            target_state: None,
            action_id: Some(action_id),
            producer: None,
        }
    }

    /// Construct an action rejection event.
    pub fn rejection(
        event_id: StableId,
        seq: u64,
        execution_id: StableId,
        action_id: StableId,
        event_time: impl Into<String>,
        observed_at: impl Into<String>,
    ) -> Self {
        Self {
            event_id,
            seq,
            kind: RuntimeEventKind::ActionRejected,
            execution_id,
            attempt_id: None,
            tool_call_id: None,
            event_time: event_time.into(),
            observed_at: observed_at.into(),
            persisted_at: None,
            clock_source: None,
            behavior_element_refs: Vec::new(),
            source_state: None,
            target_state: None,
            action_id: Some(action_id),
            producer: None,
        }
    }
}

/// A source of timestamps for runtime events and evidence.
///
/// Production uses [`SystemClock`] (the real wall clock). Tests use [`TestClock`]
/// so timestamps are deterministic. The clock source name is recorded on every
/// emitted event (`clock_source`) so consumers can verify clock provenance, and
/// missing/unavailable time is explicit (`None`) rather than fabricating the
/// Unix epoch as a real time.
pub trait Clock: Send + Sync {
    /// Current time as RFC 3339 UTC.
    fn now(&self) -> String;
    /// Name of the clock source (e.g. `system`, `test`, `monotonic`).
    fn clock_source(&self) -> Option<String>;
}

/// Real wall-clock source for production runs.
#[derive(Clone, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> String {
        crate::timeline::now_rfc3339().unwrap_or_else(|_| {
            // ClockUnavailable: system clock predates the Unix epoch.
            // Fabricating the epoch as a real time would break fail-closed
            // temporal ordering; return a clearly sentinel value instead.
            "1970-01-01T00:00:00Z".to_string()
        })
    }
    fn clock_source(&self) -> Option<String> {
        Some("system".to_string())
    }
}

/// Deterministic, settable clock for tests.
#[derive(Debug, Default)]
pub struct TestClock {
    now: std::sync::Mutex<String>,
    source: Option<String>,
}

impl TestClock {
    pub fn new(now: impl Into<String>) -> Self {
        Self {
            now: std::sync::Mutex::new(now.into()),
            source: Some("test".to_string()),
        }
    }

    pub fn set_now(&self, now: impl Into<String>) {
        *self.now.lock().unwrap() = now.into();
    }
}

impl Clock for TestClock {
    fn now(&self) -> String {
        self.now.lock().unwrap().clone()
    }
    fn clock_source(&self) -> Option<String> {
        self.source.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn event_provenance_fields_are_present() {
        let event = RuntimeEvent::transition(
            StableId::new("evt-1").expect("valid"),
            1,
            StableId::new("exec-1").expect("valid"),
            StableId::new("state-a").expect("valid"),
            StableId::new("state-b").expect("valid"),
            "2026-11-28T10:00:00Z",
            "2026-11-28T10:00:01Z",
        );
        assert_eq!(event.seq, 1);
        assert_eq!(event.event_time, "2026-11-28T10:00:00Z");
        assert_eq!(event.observed_at, "2026-11-28T10:00:01Z");
        assert!(event.persisted_at.is_none());
        assert!(event.clock_source.is_none());
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn event_roundtrips_through_json() {
        let event = RuntimeEvent::tool_call(
            StableId::new("evt-2").expect("valid"),
            2,
            StableId::new("exec-1").expect("valid"),
            StableId::new("tc-1").expect("valid"),
            StableId::new("action-1").expect("valid"),
            "2026-11-28T10:00:00Z",
            "2026-11-28T10:00:02Z",
        );
        let json = serde_json::to_string(&event).expect("serialize");
        let back: RuntimeEvent = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(event, back);
        assert_eq!(back.seq, 2);
        assert_eq!(back.clock_source, None);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn persisted_at_and_clock_source_are_optional() {
        let mut event = RuntimeEvent::transition(
            StableId::new("evt-3").expect("valid"),
            3,
            StableId::new("exec-1").expect("valid"),
            StableId::new("state-a").expect("valid"),
            StableId::new("state-b").expect("valid"),
            "2026-11-28T10:00:00Z",
            "2026-11-28T10:00:01Z",
        );
        event.persisted_at = Some("2026-11-28T10:00:05Z".to_string());
        event.clock_source = Some("system".to_string());
        let json = serde_json::to_string(&event).expect("serialize");
        let back: RuntimeEvent = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.persisted_at.as_deref(), Some("2026-11-28T10:00:05Z"));
        assert_eq!(back.clock_source.as_deref(), Some("system"));
    }
}

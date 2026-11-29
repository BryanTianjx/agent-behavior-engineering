//! Runtime Event.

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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeEvent {
    /// Event identifier.
    pub event_id: StableId,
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
    /// Event timestamp (RFC 3339).
    pub observed_at: String,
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
}

impl RuntimeEvent {
    /// Construct a state transition event.
    pub fn transition(
        event_id: StableId,
        execution_id: StableId,
        source_state: StableId,
        target_state: StableId,
        observed_at: impl Into<String>,
    ) -> Self {
        Self {
            event_id,
            kind: RuntimeEventKind::StateTransition,
            execution_id,
            attempt_id: None,
            tool_call_id: None,
            observed_at: observed_at.into(),
            behavior_element_refs: Vec::new(),
            source_state: Some(source_state),
            target_state: Some(target_state),
            action_id: None,
        }
    }
}

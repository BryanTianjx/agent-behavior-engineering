//! Behavior state transitions.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

use abe_domain::TransitionGuard;

use crate::reference::ElementRef;

/// Transition trigger.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionTrigger {
    /// Explicit trigger event.
    Event(String),
    /// Time trigger.
    Timeout,
    /// Message arrival.
    Message(ElementRef),
    /// Unconditional (transition occurs when the guard passes).
    Unconditional,
}

impl TransitionTrigger {
    /// Trigger name (used for cross-model comparison).
    pub fn name(&self) -> &str {
        match self {
            TransitionTrigger::Event(name) => name,
            TransitionTrigger::Timeout => "timeout",
            TransitionTrigger::Message(reference) => reference.as_str(),
            TransitionTrigger::Unconditional => "unconditional",
        }
    }
}

/// Behavior state transition.
///
/// Fields correspond to ABE-ARCH-001 §5.2 `BehaviorTransition`:
/// `transition_id, source_state, target_state, trigger, guard, action_refs[], invariants[], requirement_refs[]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorTransition {
    /// Transition identifier.
    pub transition_id: StableId,
    /// Source state.
    pub source_state: StableId,
    /// Target state.
    pub target_state: StableId,
    /// Trigger.
    pub trigger: TransitionTrigger,
    /// Guard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<TransitionGuard>,
    /// Reference to the action executed on trigger.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<ElementRef>,
    /// Invariant maintained by this transition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invariants: Vec<String>,
    /// Associated requirement reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

impl BehaviorTransition {
    /// Construct a state transition.
    pub fn new(
        transition_id: StableId,
        source_state: StableId,
        target_state: StableId,
        trigger: TransitionTrigger,
    ) -> Self {
        Self {
            transition_id,
            source_state,
            target_state,
            trigger,
            guard: None,
            action_refs: Vec::new(),
            invariants: Vec::new(),
            requirement_refs: Vec::new(),
        }
    }
}

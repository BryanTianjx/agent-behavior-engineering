//! Internal model AST.
//!
//! This is a **platform-owned** intermediate representation: external formats such as
//! MSC / SDL / BPMN are parsed and normalized here, and upper-layer validation and
//! compilation target only this AST, preventing tool ASTs from leaking into the domain layer.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Internal AST node kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelNodeKind {
    /// State node.
    State,
    /// State transition node.
    Transition,
    /// Interaction message node.
    Message,
    /// Process activity node.
    Activity,
    /// Process gateway node.
    Gateway,
    /// Participant declaration node (participant swimlane of interaction views such as MSC).
    Participant,
}

/// Common fields of an AST node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelNode {
    /// Node identifier.
    pub node_id: StableId,
    /// Node kind.
    pub kind: ModelNodeKind,
    /// Node name.
    pub name: String,
    /// Element reference mapping back to the IR.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<StableId>,
}

/// State node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateNode {
    /// Common fields.
    #[serde(flatten)]
    pub node: ModelNode,
    /// Whether this is the initial state.
    pub initial: bool,
    /// Whether this is a terminal state.
    pub terminal: bool,
    /// Precise state kind.
    ///
    /// `Some` means the Backend can distinguish all six values of the IR `StateKind`;
    /// a Backend that only restores the `initial` / `terminal` flags uses `None`
    /// (round-trip comparison downgrades according to the contract).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<abe_domain::StateKind>,
}

/// State transition node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionNode {
    /// Common fields.
    #[serde(flatten)]
    pub node: ModelNode,
    /// Source state identifier.
    pub source_state: StableId,
    /// Target state identifier.
    pub target_state: StableId,
    /// Trigger event.
    pub trigger: String,
    /// Guard expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<String>,
    /// References to actions executed on trigger (IR action identifiers, in IR order).
    ///
    /// Empty when the generated artifact carries no actions; therefore only Backends that
    /// declare action support include it in round-trip comparison, avoiding the no-op case
    /// of "empty set == empty set".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<StableId>,
}

/// Interaction message node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionNode {
    /// Common fields.
    #[serde(flatten)]
    pub node: ModelNode,
    /// Sender.
    pub sender: StableId,
    /// Receiver.
    pub receiver: StableId,
}

/// Internal model AST.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelAst {
    /// State nodes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<StateNode>,
    /// Transition nodes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<TransitionNode>,
    /// Message nodes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<InteractionNode>,
    /// Participant declarations (in model declaration order; empty for views implied only by message endpoints).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<ModelNode>,
}

impl ModelAst {
    /// Whether the AST is empty.
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
            && self.transitions.is_empty()
            && self.messages.is_empty()
            && self.participants.is_empty()
    }

    /// Find a state node by identifier.
    pub fn state(&self, state_id: &str) -> Option<&StateNode> {
        self.states
            .iter()
            .find(|s| s.node.node_id.as_str() == state_id)
    }

    /// Find a message node by identifier.
    pub fn message(&self, message_id: &str) -> Option<&InteractionNode> {
        self.messages
            .iter()
            .find(|m| m.node.node_id.as_str() == message_id)
    }

    /// Find a participant declaration by identifier.
    pub fn participant(&self, participant_id: &str) -> Option<&ModelNode> {
        self.participants
            .iter()
            .find(|p| p.node_id.as_str() == participant_id)
    }
}

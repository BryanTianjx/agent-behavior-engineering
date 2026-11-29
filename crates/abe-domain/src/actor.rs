//! Actors.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Actor kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    /// An external user or business party.
    User,
    /// The Agent itself.
    Agent,
    /// An external tool or service.
    Tool,
    /// An external system.
    ExternalSystem,
    /// A human approver.
    Human,
}

/// A domain participant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Actor {
    /// Stable identifier.
    pub actor_id: StableId,
    /// Display name (not used for referencing).
    pub display_name: String,
    /// Actor kind.
    pub kind: ActorKind,
    /// Associated Agent definition identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_ref: Option<StableId>,
    /// Capability declarations required by this actor.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<String>,
}

impl Actor {
    /// Construct an actor.
    pub fn new(actor_id: StableId, display_name: impl Into<String>, kind: ActorKind) -> Self {
        Self {
            actor_id,
            display_name: display_name.into(),
            kind,
            agent_ref: None,
            capability_requirements: Vec::new(),
        }
    }
}

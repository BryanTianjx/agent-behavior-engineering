//! Agent definitions.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Agent kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    /// Simple tool-calling Agent (corresponding to BP-01).
    SimpleTool,
    /// Process automation Agent (BP-02).
    Workflow,
    /// Research / analysis Agent (BP-03).
    Research,
    /// Code engineering Agent (BP-04).
    Coding,
    /// Multi-Agent collaboration (BP-05).
    MultiAgent,
    /// High-assurance Agent (BP-06).
    HighAssurance,
}

/// Agent definition: the executing subject of behavior.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDefinition {
    /// Stable identifier.
    pub agent_id: StableId,
    /// Display name.
    pub display_name: String,
    /// Agent kind.
    pub kind: AgentKind,
    /// Behavioral semantic version.
    pub behavior_version: String,
    /// Associated behavior profile identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behavior_profile_id: Option<String>,
    /// Description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl AgentDefinition {
    /// Construct an Agent definition.
    pub fn new(
        agent_id: StableId,
        display_name: impl Into<String>,
        kind: AgentKind,
        behavior_version: impl Into<String>,
    ) -> Self {
        Self {
            agent_id,
            display_name: display_name.into(),
            kind,
            behavior_version: behavior_version.into(),
            behavior_profile_id: None,
            description: None,
        }
    }
}

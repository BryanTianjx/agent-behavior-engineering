//! Goals and acceptance conditions.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Acceptance condition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptanceCriterion {
    /// Condition identifier.
    pub criterion_id: StableId,
    /// Condition description.
    pub description: String,
    /// Whether it is a mandatory condition.
    pub mandatory: bool,
    /// Associated requirement reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

/// Goal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    /// Goal identifier.
    pub goal_id: StableId,
    /// Goal description.
    pub description: String,
    /// Acceptance condition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance_criteria: Vec<AcceptanceCriterion>,
    /// Associated requirement reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

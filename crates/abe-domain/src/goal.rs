//! 目标与验收条件。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// 验收条件。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptanceCriterion {
    /// 条件标识。
    pub criterion_id: StableId,
    /// 条件描述。
    pub description: String,
    /// 是否为强制条件。
    pub mandatory: bool,
    /// 关联的需求引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

/// 目标。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    /// 目标标识。
    pub goal_id: StableId,
    /// 目标描述。
    pub description: String,
    /// 验收条件。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance_criteria: Vec<AcceptanceCriterion>,
    /// 关联的需求引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

//! 参与者（Actor）。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// 参与者种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    /// 外部用户或业务方。
    User,
    /// Agent 自身。
    Agent,
    /// 外部工具或服务。
    Tool,
    /// 外部系统。
    ExternalSystem,
    /// 人工审批者。
    Human,
}

/// 领域参与者。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Actor {
    /// 稳定标识。
    pub actor_id: StableId,
    /// 显示名称（不用于引用）。
    pub display_name: String,
    /// 参与者种类。
    pub kind: ActorKind,
    /// 关联的 Agent 定义标识。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_ref: Option<StableId>,
    /// 该参与者所需的 capability 声明。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<String>,
}

impl Actor {
    /// 构造参与者。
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

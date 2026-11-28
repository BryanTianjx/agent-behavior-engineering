//! Agent 定义。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Agent 种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    /// 简单工具调用 Agent（对应 BP-01）。
    SimpleTool,
    /// 流程自动化 Agent（BP-02）。
    Workflow,
    /// 研究/分析 Agent（BP-03）。
    Research,
    /// 代码工程 Agent（BP-04）。
    Coding,
    /// 多 Agent 协作（BP-05）。
    MultiAgent,
    /// 高保证等级 Agent（BP-06）。
    HighAssurance,
}

/// Agent 定义：行为的执行主体。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDefinition {
    /// 稳定标识。
    pub agent_id: StableId,
    /// 显示名称。
    pub display_name: String,
    /// Agent 种类。
    pub kind: AgentKind,
    /// 行为语义版本。
    pub behavior_version: String,
    /// 关联的行为画像标识。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behavior_profile_id: Option<String>,
    /// 描述。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl AgentDefinition {
    /// 构造 Agent 定义。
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

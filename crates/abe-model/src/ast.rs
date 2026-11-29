//! 内部模型 AST。
//!
//! 这是**平台自有**的中间表示：MSC / SDL / BPMN 等外部格式解析后统一落到这里，
//! 上层校验与编译只面向本 AST，避免工具 AST 泄漏到领域层。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// 内部 AST 节点种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelNodeKind {
    /// 状态节点。
    State,
    /// 状态转换节点。
    Transition,
    /// 交互消息节点。
    Message,
    /// 流程活动节点。
    Activity,
    /// 流程网关节点。
    Gateway,
    /// 参与者声明节点（MSC 等交互视图的参与者泳道）。
    Participant,
}

/// AST 节点通用字段。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelNode {
    /// 节点标识。
    pub node_id: StableId,
    /// 节点种类。
    pub kind: ModelNodeKind,
    /// 节点名称。
    pub name: String,
    /// 映射回 IR 的元素引用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<StableId>,
}

/// 状态节点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateNode {
    /// 通用字段。
    #[serde(flatten)]
    pub node: ModelNode,
    /// 是否为初始状态。
    pub initial: bool,
    /// 是否为终态。
    pub terminal: bool,
    /// 精确状态种类。
    ///
    /// `Some` 表示该 Backend 能区分 IR `StateKind` 的六个取值；只恢复
    /// `initial` / `terminal` 两位的 Backend 为 `None`（往返比较按契约降级）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<abe_domain::StateKind>,
}

/// 状态转换节点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionNode {
    /// 通用字段。
    #[serde(flatten)]
    pub node: ModelNode,
    /// 源状态标识。
    pub source_state: StableId,
    /// 目标状态标识。
    pub target_state: StableId,
    /// 触发事件。
    pub trigger: String,
    /// 守卫表达式。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<String>,
    /// 触发时执行的动作引用（IR 动作标识，按 IR 顺序）。
    ///
    /// 生成物不承载动作时为空集合；因此只有声明承载动作的 Backend 才把
    /// 它纳入往返比较，避免「空集合 == 空集合」的空转。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<StableId>,
}

/// 交互消息节点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionNode {
    /// 通用字段。
    #[serde(flatten)]
    pub node: ModelNode,
    /// 发送方。
    pub sender: StableId,
    /// 接收方。
    pub receiver: StableId,
}

/// 内部模型 AST。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelAst {
    /// 状态节点。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<StateNode>,
    /// 转换节点。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<TransitionNode>,
    /// 消息节点。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<InteractionNode>,
    /// 参与者声明（按模型声明顺序；只由消息端点隐含的视图为空）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<ModelNode>,
}

impl ModelAst {
    /// 是否为空 AST。
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
            && self.transitions.is_empty()
            && self.messages.is_empty()
            && self.participants.is_empty()
    }

    /// 按标识查找状态节点。
    pub fn state(&self, state_id: &str) -> Option<&StateNode> {
        self.states
            .iter()
            .find(|s| s.node.node_id.as_str() == state_id)
    }

    /// 按标识查找消息节点。
    pub fn message(&self, message_id: &str) -> Option<&InteractionNode> {
        self.messages
            .iter()
            .find(|m| m.node.node_id.as_str() == message_id)
    }

    /// 按标识查找参与者声明。
    pub fn participant(&self, participant_id: &str) -> Option<&ModelNode> {
        self.participants
            .iter()
            .find(|p| p.node_id.as_str() == participant_id)
    }
}

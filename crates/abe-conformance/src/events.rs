//! Runtime Event。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Runtime 事件种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeEventKind {
    /// 状态转换。
    StateTransition,
    /// 动作派发。
    ActionDispatched,
    /// 动作被拒绝。
    ActionRejected,
    /// 工具调用。
    ToolCall,
    /// 证据产生。
    EvidenceProduced,
    /// 执行完成。
    ExecutionCompleted,
}

impl RuntimeEventKind {
    /// 机器可读名称（与 serde 的 `snake_case` 表示一致）。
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

/// Runtime 事件。
///
/// 每个事件必须能映射到 Execution 与相关 IR 元素（P6）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeEvent {
    /// 事件标识。
    pub event_id: StableId,
    /// 事件种类。
    pub kind: RuntimeEventKind,
    /// 所属执行。
    pub execution_id: StableId,
    /// 所属尝试（可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_id: Option<StableId>,
    /// 所属工具调用（可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<StableId>,
    /// 事件时间戳（RFC 3339）。
    pub observed_at: String,
    /// 关联的 IR 元素引用（可为空 —— 无法关联时必须报 PARTIAL / INCONCLUSIVE）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub behavior_element_refs: Vec<String>,
    /// 源状态（状态转换事件）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_state: Option<StableId>,
    /// 目标状态（状态转换事件）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_state: Option<StableId>,
    /// 动作标识（动作 / 工具调用事件）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<StableId>,
}

impl RuntimeEvent {
    /// 构造状态转换事件。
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

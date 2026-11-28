//! 行为状态转换。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

use abe_domain::TransitionGuard;

use crate::reference::ElementRef;

/// 转换触发器。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionTrigger {
    /// 显式触发事件。
    Event(String),
    /// 时间触发。
    Timeout,
    /// 消息到达。
    Message(ElementRef),
    /// 无条件（守卫通过即转换）。
    Unconditional,
}

impl TransitionTrigger {
    /// 触发器名称（用于跨模型比较）。
    pub fn name(&self) -> &str {
        match self {
            TransitionTrigger::Event(name) => name,
            TransitionTrigger::Timeout => "timeout",
            TransitionTrigger::Message(reference) => reference.as_str(),
            TransitionTrigger::Unconditional => "unconditional",
        }
    }
}

/// 行为状态转换。
///
/// 字段对应 ABE-ARCH-001 §5.2 `BehaviorTransition`：
/// `transition_id, source_state, target_state, trigger, guard, action_refs[], invariants[], requirement_refs[]`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorTransition {
    /// 转换标识。
    pub transition_id: StableId,
    /// 源状态。
    pub source_state: StableId,
    /// 目标状态。
    pub target_state: StableId,
    /// 触发器。
    pub trigger: TransitionTrigger,
    /// 守卫。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<TransitionGuard>,
    /// 触发时执行的动作引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<ElementRef>,
    /// 该转换维持的不变量。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invariants: Vec<String>,
    /// 关联的需求引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

impl BehaviorTransition {
    /// 构造状态转换。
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

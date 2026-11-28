//! 行为状态与转换守卫。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// 状态种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateKind {
    /// 初始态。
    Initial,
    /// 正常中间态。
    Normal,
    /// 等待态（如等待工具结果）。
    Waiting,
    /// 终态（成功）。
    TerminalSuccess,
    /// 终态（失败）。
    TerminalFailure,
    /// 终态（取消）。
    TerminalCancelled,
}

impl StateKind {
    /// 是否为终态。
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            StateKind::TerminalSuccess | StateKind::TerminalFailure | StateKind::TerminalCancelled
        )
    }
}

/// 行为状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorState {
    /// 状态标识。
    pub state_id: StableId,
    /// 状态名称。
    pub name: String,
    /// 状态种类。
    pub kind: StateKind,
    /// 关联的需求引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

/// 状态转换守卫表达式。
///
/// R1.0 只承载受控表达式子集的**文本形式**；求值由 Validator / Backend 承担，
/// 不在本 crate 内引入表达式引擎。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TransitionGuard(pub String);

impl TransitionGuard {
    /// 构造守卫。
    pub fn new(expression: impl Into<String>) -> Self {
        Self(expression.into())
    }

    /// 表达式文本。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    /// 六种 `StateKind`：终态判定是 SDL / BPMN / MSC 三个后端与编译器共用的语义，
    /// 这里把它逐值钉住（穷举，新增变体会导致本测试无法编译）。
    const ALL_KINDS: [StateKind; 6] = [
        StateKind::Initial,
        StateKind::Normal,
        StateKind::Waiting,
        StateKind::TerminalSuccess,
        StateKind::TerminalFailure,
        StateKind::TerminalCancelled,
    ];

    #[test]
    fn only_the_three_terminal_kinds_are_terminal() {
        let terminal: Vec<StateKind> = ALL_KINDS
            .iter()
            .copied()
            .filter(StateKind::is_terminal)
            .collect();
        assert_eq!(
            terminal,
            vec![
                StateKind::TerminalSuccess,
                StateKind::TerminalFailure,
                StateKind::TerminalCancelled
            ],
            "Initial / Normal / Waiting 都不是终态"
        );
        assert!(!StateKind::Initial.is_terminal());
        assert!(!StateKind::Normal.is_terminal());
        assert!(
            !StateKind::Waiting.is_terminal(),
            "等待态仍可继续转换，不得被当作终态"
        );
    }

    #[test]
    fn boolean_projection_collapses_the_three_terminal_kinds() {
        // 降级投影：只有 (initial, terminal) 两个布尔位的目标模型（Runtime Contract、
        // BPMN 的单一 end 语义）无法区分三种终态 —— 这是已知的语义损失，
        // 三个终态必须投影到同一个 (false, true)。
        //
        // 投影口径由消费者（abe-compiler / abe-cli 往返测试）使用：
        // initial = matches!(kind, StateKind::Initial)，terminal = kind.is_terminal()。
        fn project(kind: StateKind) -> (bool, bool) {
            (matches!(kind, StateKind::Initial), kind.is_terminal())
        }

        assert_eq!(project(StateKind::Initial), (true, false));
        assert_eq!(project(StateKind::Normal), (false, false));
        assert_eq!(project(StateKind::Waiting), (false, false));
        assert_eq!(project(StateKind::TerminalSuccess), (false, true));
        assert_eq!(project(StateKind::TerminalFailure), (false, true));
        assert_eq!(project(StateKind::TerminalCancelled), (false, true));

        // 语义损失是**真实**的：六值塌缩成三种投影结果。
        let mut projected: Vec<(bool, bool)> = ALL_KINDS.iter().copied().map(project).collect();
        projected.sort_unstable();
        projected.dedup();
        assert_eq!(
            projected.len(),
            3,
            "六种状态种类投影后只剩三种 (initial, terminal) 组合 —— 这就是降级损失"
        );
    }

    #[test]
    fn state_kind_serializes_to_snake_case_and_round_trips() {
        let expected = [
            ("\"initial\"", StateKind::Initial),
            ("\"normal\"", StateKind::Normal),
            ("\"waiting\"", StateKind::Waiting),
            ("\"terminal_success\"", StateKind::TerminalSuccess),
            ("\"terminal_failure\"", StateKind::TerminalFailure),
            ("\"terminal_cancelled\"", StateKind::TerminalCancelled),
        ];
        for (json, kind) in expected {
            assert_eq!(serde_json::to_string(&kind).expect("serialize"), json);
            let parsed: StateKind =
                serde_json::from_str(json).expect("deserialize must accept the emitted name");
            assert_eq!(parsed, kind);
        }
    }

    #[test]
    fn all_kinds_are_pairwise_distinct() {
        for (i, left) in ALL_KINDS.iter().enumerate() {
            for right in &ALL_KINDS[i + 1..] {
                assert_ne!(left, right, "{left:?} 与 {right:?} 不得相等");
            }
            assert_eq!(*left, *left, "相等必须自反");
        }
    }

    #[test]
    fn behavior_state_equality_includes_kind() {
        let base = BehaviorState {
            state_id: StableId::new("WAITING_TOOL").expect("valid id"),
            name: "Waiting for tool".to_string(),
            kind: StateKind::Waiting,
            requirement_refs: Vec::new(),
        };
        assert_eq!(base.clone(), base);

        let mut other = base.clone();
        other.kind = StateKind::TerminalFailure;
        assert_ne!(
            base, other,
            "只有种类不同也算不同状态 —— 往返比较依赖这个语义"
        );

        let mut renamed = base.clone();
        renamed.name = "Waiting".to_string();
        assert_ne!(base, renamed, "显示名称参与相等比较（IR 内的字段语义）");
    }

    #[test]
    fn transition_guard_is_a_transparent_string() {
        let guard = TransitionGuard::new("result.ok == true");
        assert_eq!(guard.as_str(), "result.ok == true");
        assert_eq!(
            serde_json::to_string(&guard).expect("serialize guard"),
            "\"result.ok == true\"",
            "守卫在 IR JSON 里必须是裸字符串（透明序列化）"
        );
        let parsed: TransitionGuard =
            serde_json::from_str("\"result.ok == true\"").expect("deserialize guard");
        assert_eq!(parsed, guard);
    }
}

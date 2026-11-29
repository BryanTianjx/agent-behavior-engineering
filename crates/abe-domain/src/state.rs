//! Behavior states and transition guards.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// State kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateKind {
    /// Initial state.
    Initial,
    /// Normal intermediate state.
    Normal,
    /// Waiting state (e.g. waiting for a tool result).
    Waiting,
    /// Terminal state (success).
    TerminalSuccess,
    /// Terminal state (failure).
    TerminalFailure,
    /// Terminal state (cancelled).
    TerminalCancelled,
}

impl StateKind {
    /// Whether it is a terminal state.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            StateKind::TerminalSuccess | StateKind::TerminalFailure | StateKind::TerminalCancelled
        )
    }
}

/// Behavior state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorState {
    /// State identifier.
    pub state_id: StableId,
    /// State name.
    pub name: String,
    /// State kind.
    pub kind: StateKind,
    /// Associated requirement reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

/// State transition guard expression.
///
/// R1.0 carries only the **text form** of a controlled expression subset; evaluation is the responsibility of the Validator / Backend,
/// and no expression engine is introduced in this crate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TransitionGuard(pub String);

impl TransitionGuard {
    /// Construct a guard.
    pub fn new(expression: impl Into<String>) -> Self {
        Self(expression.into())
    }

    /// Expression text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The six `StateKind` variants: terminal-state determination is a semantic shared by the SDL / BPMN / MSC backends and the compiler,
    /// and it is pinned value by value here (exhaustive, so adding a variant breaks this test at compile time).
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
            "Initial / Normal / Waiting are not terminal states"
        );
        assert!(!StateKind::Initial.is_terminal());
        assert!(!StateKind::Normal.is_terminal());
        assert!(
            !StateKind::Waiting.is_terminal(),
            "A waiting state can still transition and must not be treated as terminal"
        );
    }

    #[test]
    fn boolean_projection_collapses_the_three_terminal_kinds() {
        // Downgrade projection: target models with only the two boolean bits (initial, terminal) (Runtime Contract,
        // and BPMN's single-end semantics) cannot distinguish the three terminal states -- this is a known semantic loss,
        // and all three terminal states must project to the same (false, true).
        //
        // The projection convention is used by consumers (abe-compiler / abe-cli round-trip tests):
        // initial = matches!(kind, StateKind::Initial), terminal = kind.is_terminal().
        fn project(kind: StateKind) -> (bool, bool) {
            (matches!(kind, StateKind::Initial), kind.is_terminal())
        }

        assert_eq!(project(StateKind::Initial), (true, false));
        assert_eq!(project(StateKind::Normal), (false, false));
        assert_eq!(project(StateKind::Waiting), (false, false));
        assert_eq!(project(StateKind::TerminalSuccess), (false, true));
        assert_eq!(project(StateKind::TerminalFailure), (false, true));
        assert_eq!(project(StateKind::TerminalCancelled), (false, true));

        // The semantic loss is **real**: six values collapse into three projection results.
        let mut projected: Vec<(bool, bool)> = ALL_KINDS.iter().copied().map(project).collect();
        projected.sort_unstable();
        projected.dedup();
        assert_eq!(
            projected.len(),
            3,
            "Six state kinds collapse to only three (initial, terminal) combinations after projection -- this is the downgrade loss"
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
                assert_ne!(left, right, "{left:?} and {right:?} must not be equal");
            }
            assert_eq!(*left, *left, "Equality must be reflexive");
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
            "A different kind alone makes a different state -- round-trip comparison relies on this semantic"
        );

        let mut renamed = base.clone();
        renamed.name = "Waiting".to_string();
        assert_ne!(
            base, renamed,
            "Display name participates in equality comparison (field semantics within the IR)"
        );
    }

    #[test]
    fn transition_guard_is_a_transparent_string() {
        let guard = TransitionGuard::new("result.ok == true");
        assert_eq!(guard.as_str(), "result.ok == true");
        assert_eq!(
            serde_json::to_string(&guard).expect("serialize guard"),
            "\"result.ok == true\"",
            "A guard must be a bare string in IR JSON (transparent serialization)"
        );
        let parsed: TransitionGuard =
            serde_json::from_str("\"result.ok == true\"").expect("deserialize guard");
        assert_eq!(parsed, guard);
    }
}

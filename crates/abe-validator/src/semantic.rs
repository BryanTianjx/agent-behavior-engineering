//! Semantic rule set.

use serde::{Deserialize, Serialize};

use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;

/// A single semantic rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticRule {
    /// Rule identifier.
    pub rule_id: String,
    /// Rule description.
    pub description: String,
    /// Rule severity level.
    pub severity: String,
}

/// Semantic rule set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticRuleSet {
    /// Rule set version.
    pub rule_set_version: String,
    /// Rules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<SemanticRule>,
}

impl SemanticRuleSet {
    /// R1.0 built-in rule set.
    pub fn builtin_v0_1() -> Self {
        Self {
            rule_set_version: "0.1.0".to_string(),
            rules: vec![
                SemanticRule {
                    rule_id: "SEM-STATE-TERMINAL".to_string(),
                    description: "terminal states must not have outgoing transitions".to_string(),
                    severity: "error".to_string(),
                },
                SemanticRule {
                    rule_id: "SEM-TRANSITION-REACHABLE".to_string(),
                    description: "every transition source state must be reachable from an initial state"
                        .to_string(),
                    severity: "error".to_string(),
                },
                SemanticRule {
                    rule_id: "SEM-EVIDENCE-REQUIRED".to_string(),
                    description: "an action that requires completion must bind a mandatory evidence requirement"
                        .to_string(),
                    severity: "error".to_string(),
                },
                SemanticRule {
                    rule_id: "SEM-CAPABILITY-REQUIRED".to_string(),
                    description: "an action with medium or high risk must declare a capability requirement"
                        .to_string(),
                    severity: "error".to_string(),
                },
                SemanticRule {
                    rule_id: "SEM-ACTION-BOUND-TO-TRANSITION".to_string(),
                    description:
                        "an action that requires a capability or a medium/high risk must be bound to at least one transition, otherwise the Runtime Contract cannot constrain when it may be dispatched"
                            .to_string(),
                    severity: "error".to_string(),
                },
            ],
        }
    }

    /// Number of rules.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

/// Semantic validation report.
#[derive(Clone, Debug, Default)]
pub struct SemanticValidationReport {
    /// Diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// Rule set version executed.
    pub rule_set_version: String,
}

impl SemanticValidationReport {
    /// Whether it passed (no Error-level diagnostics).
    pub fn passed(&self) -> bool {
        !self.diagnostics.iter().any(|d| d.is_blocking())
    }
}

/// Execute the semantic rule set.
pub fn apply_semantic_rules(
    ir: &CanonicalIrPackage,
    rule_set: &SemanticRuleSet,
) -> SemanticValidationReport {
    let mut diagnostics = Vec::new();

    // SEM-STATE-TERMINAL: a terminal state must not have outgoing edges
    for transition in &ir.transitions {
        if let Some(state) = ir.state(transition.source_state.as_str()) {
            if state.kind.is_terminal() {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Semantic, 2),
                        format!(
                            "terminal state `{}` must not have an outgoing transition to `{}`",
                            state.state_id, transition.target_state
                        ),
                    )
                    .element_ref(format!("state:{}", state.state_id))
                    .element_ref(format!("transition:{}", transition.transition_id))
                    .remediation("remove the transition or move it to a non-terminal state")
                    .build(),
                );
            }
        }
    }

    // SEM-TRANSITION-REACHABLE: the source state must be reachable from the initial state
    let initial_states: Vec<&str> = ir
        .states
        .iter()
        .filter(|s| matches!(s.kind, abe_domain::StateKind::Initial))
        .map(|s| s.state_id.as_str())
        .collect();
    let reachable = compute_reachable(ir, &initial_states);
    for transition in &ir.transitions {
        let source = transition.source_state.as_str();
        if !reachable.iter().any(|s| s == source) {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Semantic, 3),
                    format!(
                        "transition source state `{source}` is not reachable from any initial state"
                    ),
                )
                .element_ref(format!("state:{source}"))
                .element_ref(format!("transition:{}", transition.transition_id))
                .remediation("declare an initial state or remove the unreachable transition")
                .build(),
            );
        }
    }

    // SEM-EVIDENCE-REQUIRED: completion-related actions must be bound to mandatory evidence requirements
    for action in &ir.actions {
        if action.risk_class == abe_domain::RiskClass::Low {
            continue;
        }
        if action.evidence_requirements.is_empty() {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Semantic, 4),
                    format!(
                        "action `{}` has {} risk but declares no evidence requirement",
                        action.action_id,
                        action.risk_class.as_str()
                    ),
                )
                .element_ref(format!("action:{}", action.action_id))
                .remediation("bind a mandatory evidence requirement to the action")
                .build(),
            );
        }
    }

    // SEM-CAPABILITY-REQUIRED: medium- and high-risk actions must declare a capability
    for action in &ir.actions {
        if matches!(
            action.risk_class,
            abe_domain::RiskClass::Medium | abe_domain::RiskClass::High
        ) && action.capability_requirements.is_empty()
        {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Semantic, 5),
                    format!(
                        "action `{}` has {} risk but declares no capability requirement",
                        action.action_id,
                        action.risk_class.as_str()
                    ),
                )
                .element_ref(format!("action:{}", action.action_id))
                .remediation("declare the capability required to execute the action")
                .build(),
            );
        }
    }

    // SEM-ACTION-BOUND-TO-TRANSITION: an action must be bound to a transition
    //
    // An action not bound to any transition has an empty "set of states in which it may occur",
    // so the Runtime Contract cannot express "this action may only occur in state X",
    // and invariants (such as I2: dispatch_read_tool is legal only in WAITING_TOOL)
    // would be silently lost; this is a variant of the "transition pseudo-losslessness" risk and must be caught at the semantic layer.
    for action in &ir.actions {
        let needs_binding = !action.capability_requirements.is_empty()
            || matches!(
                action.risk_class,
                abe_domain::RiskClass::Medium | abe_domain::RiskClass::High
            );
        if !needs_binding {
            continue;
        }
        let bound = ir.transitions.iter().any(|t| {
            t.action_refs
                .iter()
                .any(|r| r.id() == action.action_id.as_str())
        });
        if !bound {
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Semantic, 6),
                    format!(
                        "action `{}` declares a capability requirement or a non-low risk but is not bound to any transition; the Runtime Contract would not be able to constrain the states in which it may be dispatched",
                        action.action_id
                    ),
                )
                .element_ref(format!("action:{}", action.action_id))
                .remediation(
                    "bind the action to a transition (action_refs) so the contract can constrain when it may run",
                )
                .build(),
            );
        }
    }

    SemanticValidationReport {
        diagnostics,
        rule_set_version: rule_set.rule_set_version.clone(),
    }
}

/// Compute the set of states reachable from a given initial state.
pub fn compute_reachable(ir: &CanonicalIrPackage, initial_states: &[&str]) -> Vec<String> {
    let mut reachable: Vec<String> = initial_states.iter().map(|s| s.to_string()).collect();
    let mut changed = true;
    while changed {
        changed = false;
        for transition in &ir.transitions {
            let source = transition.source_state.as_str();
            let target = transition.target_state.as_str();
            if reachable.iter().any(|s| s == source) && !reachable.iter().any(|s| s == target) {
                reachable.push(target.to_string());
                changed = true;
            }
        }
    }
    reachable.sort();
    reachable
}

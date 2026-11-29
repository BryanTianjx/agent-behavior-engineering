//! Compilation gate.
//!
//! ABE-ENG-001 §3.1 step 5: **must not be marked release-ready without passing the gate**.

use serde::{Deserialize, Serialize};

use abe_diagnostics::Diagnostic;

/// Gate decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateDecision {
    /// Allow release.
    Allow,
    /// Deny release.
    Deny,
}

/// Compilation gate.
#[derive(Clone, Debug)]
pub struct CompilationGate {
    /// Whether verification passing is required.
    pub require_validation_passed: bool,
    /// Whether the presence of schema / semantic verification reports is required.
    pub require_reports: bool,
}

impl Default for CompilationGate {
    fn default() -> Self {
        Self {
            require_validation_passed: true,
            require_reports: true,
        }
    }
}

impl CompilationGate {
    /// Evaluate the gate.
    ///
    /// Key rule: **UNKNOWN / missing verification reports must never be released** (fail-closed).
    pub fn evaluate(
        &self,
        validation_passed: Option<bool>,
        diagnostics: &[Diagnostic],
    ) -> (GateDecision, Vec<String>) {
        let mut reasons = Vec::new();
        let mut blocking = false;

        match validation_passed {
            Some(true) => {}
            Some(false) => {
                blocking = true;
                reasons.push("validation did not pass".to_string());
            }
            None => {
                if self.require_validation_passed {
                    blocking = true;
                    reasons.push("validation result is missing (fail-closed)".to_string());
                }
            }
        }

        if self.require_reports && validation_passed.is_none() {
            blocking = true;
            // A missing report is also "missing evidence": a Deny must carry a locatable reason, otherwise empty reasons could be read as
            // "no blocking reason" (ABE-ENG-001 §10 forbids using an empty report to mask an error state).
            reasons.push("validation reports are missing (require_reports)".to_string());
        }

        let error_count = diagnostics.iter().filter(|d| d.is_blocking()).count();
        if error_count > 0 {
            blocking = true;
            reasons.push(format!("{error_count} blocking diagnostic(s) present"));
        }

        if blocking {
            (GateDecision::Deny, reasons)
        } else {
            (GateDecision::Allow, reasons)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abe_diagnostics::{DiagnosticCategory, DiagnosticCode};

    /// A strict gate that requires only "verification passed" and not reports -- used to isolate `require_reports` from the
    /// fail-closed decision; otherwise the two rules would mask each other.
    fn validation_only_gate() -> CompilationGate {
        CompilationGate {
            require_validation_passed: true,
            require_reports: false,
        }
    }

    fn blocking_diagnostic(message: &str) -> Diagnostic {
        Diagnostic::error(
            DiagnosticCode::new(DiagnosticCategory::Semantic, 2),
            message.to_string(),
        )
        .build()
    }

    fn warning_diagnostic(message: &str) -> Diagnostic {
        Diagnostic::warning(
            DiagnosticCode::new(DiagnosticCategory::Semantic, 3),
            message.to_string(),
        )
        .build()
    }

    #[test]
    fn default_gate_requires_validation_and_reports() {
        let gate = CompilationGate::default();
        assert!(
            gate.require_validation_passed && gate.require_reports,
            "The default gate must be fail-closed: both verification passing and report presence are required"
        );
    }

    #[test]
    fn approved_validation_without_diagnostics_allows() {
        let (decision, reasons) = CompilationGate::default().evaluate(Some(true), &[]);
        assert_eq!(decision, GateDecision::Allow);
        assert!(
            reasons.is_empty(),
            "Allowing should not produce gate reasons: {reasons:?}"
        );
    }

    #[test]
    fn failed_validation_denies_with_locatable_reason() {
        // Sensitivity anchor: this case must turn red after removing `Some(false) => blocking = true`.
        let (decision, reasons) = CompilationGate::default().evaluate(Some(false), &[]);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(reasons, vec!["validation did not pass".to_string()]);
    }

    #[test]
    fn missing_validation_denies_when_required() {
        // Core fail-closed assertion: a missing verification result => deny.
        // Sensitivity anchor: this case must turn red after inverting `if self.require_validation_passed`.
        let (decision, reasons) = validation_only_gate().evaluate(None, &[]);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(
            reasons,
            vec!["validation result is missing (fail-closed)".to_string()],
            "A Deny for a missing verification result must spell out the fail-closed reason"
        );
    }

    #[test]
    fn missing_validation_denies_with_default_gate_for_both_reasons() {
        let (decision, reasons) = CompilationGate::default().evaluate(None, &[]);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(
            reasons,
            vec![
                "validation result is missing (fail-closed)".to_string(),
                "validation reports are missing (require_reports)".to_string(),
            ],
            "When verification is missing, both requirements are unmet and each reason must be locatable"
        );
    }

    #[test]
    fn missing_reports_alone_denies_with_non_empty_reason() {
        // Even with `require_validation_passed = false`, a denial can still happen due to a missing report -- this is
        // the other leg of "missing evidence must not be judged success", and the Deny must also give a reason.
        let gate = CompilationGate {
            require_validation_passed: false,
            require_reports: true,
        };
        let (decision, reasons) = gate.evaluate(None, &[]);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(
            reasons,
            vec!["validation reports are missing (require_reports)".to_string()],
            "A Deny caused solely by a missing report must not return empty reasons"
        );
    }

    #[test]
    fn missing_validation_allows_only_when_nothing_is_required() {
        let gate = CompilationGate {
            require_validation_passed: false,
            require_reports: false,
        };
        let (decision, reasons) = gate.evaluate(None, &[]);
        assert_eq!(decision, GateDecision::Allow);
        assert!(
            reasons.is_empty(),
            "No reasons should be produced when nothing is required: {reasons:?}"
        );
    }

    #[test]
    fn blocking_diagnostics_deny_with_counted_reason() {
        let diagnostics = vec![
            blocking_diagnostic("terminal state has outgoing transition"),
            blocking_diagnostic("action requires an undeclared capability"),
            warning_diagnostic("display name differs from element id"),
        ];
        assert_eq!(
            diagnostics.iter().filter(|d| d.is_blocking()).count(),
            2,
            "Precondition: two errors + one warning"
        );

        let (decision, reasons) = CompilationGate::default().evaluate(Some(true), &diagnostics);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(
            reasons,
            vec!["2 blocking diagnostic(s) present".to_string()],
            "A blocking reason must give a verifiable diagnostic count"
        );
    }

    #[test]
    fn warning_diagnostics_alone_do_not_deny() {
        let diagnostics = vec![warning_diagnostic(
            "display name is not used for references",
        )];
        let (decision, reasons) = CompilationGate::default().evaluate(Some(true), &diagnostics);
        assert_eq!(
            decision,
            GateDecision::Allow,
            "Warnings do not block: {reasons:?}"
        );
        assert!(reasons.is_empty());
    }

    #[test]
    fn validation_diagnostic_blocking_flag_tracks_severity() {
        // The gate relies on `is_blocking`: pin down which severities count as blocking here, so severity semantics cannot drift
        // and cause the gate to silently allow.
        assert!(blocking_diagnostic("error").is_blocking());
        assert!(!warning_diagnostic("warning").is_blocking());
    }

    #[test]
    fn gate_decision_serializes_to_snake_case() {
        // CLI / REST output serializes GateDecision directly, so decision names are part of the external contract.
        assert_eq!(
            serde_json::to_string(&GateDecision::Allow).expect("serialize allow"),
            "\"allow\""
        );
        assert_eq!(
            serde_json::to_string(&GateDecision::Deny).expect("serialize deny"),
            "\"deny\""
        );
    }
}

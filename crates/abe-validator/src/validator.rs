//! Validation orchestration.

use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;

use crate::reference::{check_reference_integrity, ReferenceIntegrityReport};
use crate::semantic::{apply_semantic_rules, SemanticRuleSet, SemanticValidationReport};

/// Full validation report.
#[derive(Clone, Debug, Default)]
pub struct ValidationReport {
    /// Reference integrity result.
    pub reference_integrity: ReferenceIntegrityReport,
    /// Semantic validation result.
    pub semantic: SemanticValidationReport,
}

impl ValidationReport {
    /// Merge all diagnostics.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut all = self.reference_integrity.diagnostics.clone();
        all.extend(self.semantic.diagnostics.iter().cloned());
        all
    }

    /// Whether it passed (no Error-level diagnostics).
    pub fn passed(&self) -> bool {
        !self.diagnostics().iter().any(|d| d.is_blocking())
    }
}

/// ABE semantic validator.
#[derive(Clone, Debug)]
pub struct Validator {
    rule_set: SemanticRuleSet,
}

impl Validator {
    /// Construct a validator.
    pub fn new(rule_set: SemanticRuleSet) -> Self {
        Self { rule_set }
    }

    /// Construct with the built-in rule set.
    pub fn builtin() -> Self {
        Self::new(SemanticRuleSet::builtin_v0_1())
    }

    /// Rule set.
    pub fn rule_set(&self) -> &SemanticRuleSet {
        &self.rule_set
    }

    /// Validate the IR.
    pub fn validate(&self, ir: &CanonicalIrPackage) -> ValidationReport {
        ValidationReport {
            reference_integrity: check_reference_integrity(ir),
            semantic: apply_semantic_rules(ir, &self.rule_set),
        }
    }
}

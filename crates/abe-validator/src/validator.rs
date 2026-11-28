//! 验证编排。

use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;

use crate::reference::{check_reference_integrity, ReferenceIntegrityReport};
use crate::semantic::{apply_semantic_rules, SemanticRuleSet, SemanticValidationReport};

/// 完整验证报告。
#[derive(Clone, Debug, Default)]
pub struct ValidationReport {
    /// 引用完整性结果。
    pub reference_integrity: ReferenceIntegrityReport,
    /// 语义校验结果。
    pub semantic: SemanticValidationReport,
}

impl ValidationReport {
    /// 合并全部诊断。
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut all = self.reference_integrity.diagnostics.clone();
        all.extend(self.semantic.diagnostics.iter().cloned());
        all
    }

    /// 是否通过（无 error 级诊断）。
    pub fn passed(&self) -> bool {
        !self.diagnostics().iter().any(|d| d.is_blocking())
    }
}

/// ABE 语义验证器。
#[derive(Clone, Debug)]
pub struct Validator {
    rule_set: SemanticRuleSet,
}

impl Validator {
    /// 构造验证器。
    pub fn new(rule_set: SemanticRuleSet) -> Self {
        Self { rule_set }
    }

    /// 使用内置规则集构造。
    pub fn builtin() -> Self {
        Self::new(SemanticRuleSet::builtin_v0_1())
    }

    /// 规则集。
    pub fn rule_set(&self) -> &SemanticRuleSet {
        &self.rule_set
    }

    /// 校验 IR。
    pub fn validate(&self, ir: &CanonicalIrPackage) -> ValidationReport {
        ValidationReport {
            reference_integrity: check_reference_integrity(ir),
            semantic: apply_semantic_rules(ir, &self.rule_set),
        }
    }
}

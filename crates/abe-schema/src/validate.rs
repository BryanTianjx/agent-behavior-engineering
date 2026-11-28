//! 结构校验。

use serde_json::Value;

use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode, SourceLocation};

/// 结构校验报告。
#[derive(Clone, Debug, Default)]
pub struct StructuralValidationReport {
    /// 诊断列表。
    pub diagnostics: Vec<Diagnostic>,
    /// 是否通过（无 error 级诊断）。
    pub passed: bool,
}

impl StructuralValidationReport {
    /// 构造报告。
    pub fn new(diagnostics: Vec<Diagnostic>) -> Self {
        let passed = !diagnostics.iter().any(|d| d.is_blocking());
        Self {
            diagnostics,
            passed,
        }
    }
}

/// JSON Schema 结构校验器。
#[derive(Clone, Debug)]
pub struct SchemaValidator {
    /// Schema 内容。
    schema: Value,
    /// Schema 名称（用于诊断来源）。
    schema_name: String,
}

impl SchemaValidator {
    /// 构造校验器。
    pub fn new(schema_name: impl Into<String>, schema: Value) -> Self {
        Self {
            schema,
            schema_name: schema_name.into(),
        }
    }

    /// 校验实例。
    pub fn validate(&self, instance: &Value) -> StructuralValidationReport {
        let validator = match jsonschema::validator_for(&self.schema) {
            Ok(v) => v,
            Err(e) => {
                let diag = Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Schema, 900),
                    format!("invalid json schema `{}`: {e}", self.schema_name),
                )
                .source_artifact(self.schema_name.clone())
                .build();
                return StructuralValidationReport::new(vec![diag]);
            }
        };

        let mut diagnostics = Vec::new();
        for error in validator.iter_errors(instance) {
            let pointer = error.instance_path().to_string();
            let code = DiagnosticCode::new(DiagnosticCategory::Schema, 1);
            let mut builder = Diagnostic::error(code, error.to_string())
                .source_artifact(self.schema_name.clone())
                .remediation("Correct the field to satisfy the schema definition");
            if !pointer.is_empty() {
                builder = builder.element_ref(format!("json_pointer:{pointer}"));
            }
            diagnostics.push(builder.build());
        }
        StructuralValidationReport::new(diagnostics)
    }

    /// 校验并返回首个定位（用于 CLI 文本输出）。
    pub fn primary_location(&self) -> Option<SourceLocation> {
        None
    }
}

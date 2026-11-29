//! Structural validation.

use serde_json::Value;

use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode, SourceLocation};

/// Structural validation report.
#[derive(Clone, Debug, Default)]
pub struct StructuralValidationReport {
    /// List of diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// Whether it passed (no Error-level diagnostics).
    pub passed: bool,
}

impl StructuralValidationReport {
    /// Construct a report.
    pub fn new(diagnostics: Vec<Diagnostic>) -> Self {
        let passed = !diagnostics.iter().any(|d| d.is_blocking());
        Self {
            diagnostics,
            passed,
        }
    }
}

/// JSON Schema structural validator.
#[derive(Clone, Debug)]
pub struct SchemaValidator {
    /// Schema content.
    schema: Value,
    /// Schema name (used as the diagnostic source).
    schema_name: String,
}

impl SchemaValidator {
    /// Construct a validator.
    pub fn new(schema_name: impl Into<String>, schema: Value) -> Self {
        Self {
            schema,
            schema_name: schema_name.into(),
        }
    }

    /// Validate an instance.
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

    /// Validate and return the first span (for CLI text output).
    pub fn primary_location(&self) -> Option<SourceLocation> {
        None
    }
}

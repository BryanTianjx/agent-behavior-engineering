//! Human-readable and machine-readable output rendering.

use abe_diagnostics::Diagnostic;
use serde::Serialize;

/// The JSON view of a diagnostic (consistent with the `abe-diagnostics` serialization structure).
#[derive(Debug, Serialize)]
pub struct DiagnosticJson {
    /// Diagnostic code.
    pub code: String,
    /// Severity level.
    pub severity: String,
    /// Diagnostic category.
    pub category: String,
    /// Message.
    pub message: String,
    /// Element reference.
    pub element_refs: Vec<String>,
}

/// Render a diagnostic as JSON.
pub fn render_json(diagnostics: &[Diagnostic]) -> String {
    let view: Vec<DiagnosticJson> = diagnostics
        .iter()
        .map(|d| DiagnosticJson {
            code: d.code.to_string(),
            severity: d.severity.as_str().to_string(),
            category: d.category.as_str().to_string(),
            message: d.message.clone(),
            element_refs: d.element_refs.clone(),
        })
        .collect();
    serde_json::to_string_pretty(&view).unwrap_or_else(|_| "[]".to_string())
}

/// Render a diagnostic as text.
pub fn render_diagnostics(diagnostics: &[Diagnostic]) -> String {
    if diagnostics.is_empty() {
        return "no diagnostics".to_string();
    }
    let mut out = String::new();
    for d in diagnostics {
        out.push_str(&format!(
            "[{}] {}: {}\n",
            d.severity.as_str(),
            d.code,
            d.message
        ));
        if !d.element_refs.is_empty() {
            out.push_str(&format!("    elements: {}\n", d.element_refs.join(", ")));
        }
        if let Some(hint) = &d.remediation_hint {
            out.push_str(&format!("    hint: {hint}\n"));
        }
    }
    out
}

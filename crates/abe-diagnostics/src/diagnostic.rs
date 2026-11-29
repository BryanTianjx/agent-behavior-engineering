//! Diagnostic structure and builder.

use serde::{Deserialize, Serialize};

use abe_core::Severity;

use crate::code::{DiagnosticCategory, DiagnosticCode};
use crate::span::{RelatedLocation, SourceLocation};

/// Structured diagnostic (ABE-ENG-001 §10).
///
/// All validation and conversion commands must be able to emit machine-readable JSON diagnostics; error states must not be masked
/// by an empty report or a default success.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// Diagnostic code, for example `ABE-SEM-002`.
    pub code: DiagnosticCode,
    /// Severity level.
    pub severity: Severity,
    /// Diagnostic category.
    pub category: DiagnosticCategory,
    /// Human-readable message.
    pub message: String,
    /// Primary span.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_location: Option<SourceLocation>,
    /// Related spans.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_locations: Vec<RelatedLocation>,
    /// Associated IR element reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub element_refs: Vec<String>,
    /// Associated requirement reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<String>,
    /// Fix hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation_hint: Option<String>,
    /// Source artifact reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_artifact_ref: Option<String>,
}

impl Diagnostic {
    /// Create a diagnostic at the Error level.
    pub fn error(code: DiagnosticCode, message: impl Into<String>) -> DiagnosticBuilder {
        DiagnosticBuilder::new(code, Severity::Error, message)
    }

    /// Create a diagnostic at the Warning level.
    pub fn warning(code: DiagnosticCode, message: impl Into<String>) -> DiagnosticBuilder {
        DiagnosticBuilder::new(code, Severity::Warning, message)
    }

    /// Whether it blocks a gate.
    pub fn is_blocking(&self) -> bool {
        self.severity.is_blocking()
    }
}

/// Diagnostic builder.
pub struct DiagnosticBuilder {
    code: DiagnosticCode,
    severity: Severity,
    message: String,
    primary_location: Option<SourceLocation>,
    related_locations: Vec<RelatedLocation>,
    element_refs: Vec<String>,
    requirement_refs: Vec<String>,
    remediation_hint: Option<String>,
    source_artifact_ref: Option<String>,
}

impl DiagnosticBuilder {
    /// Create a builder.
    pub fn new(code: DiagnosticCode, severity: Severity, message: impl Into<String>) -> Self {
        Self {
            code,
            severity,
            message: message.into(),
            primary_location: None,
            related_locations: Vec::new(),
            element_refs: Vec::new(),
            requirement_refs: Vec::new(),
            remediation_hint: None,
            source_artifact_ref: None,
        }
    }

    /// Set the primary span.
    pub fn primary_location(mut self, location: SourceLocation) -> Self {
        self.primary_location = Some(location);
        self
    }

    /// Append a related span.
    pub fn related_location(mut self, related: RelatedLocation) -> Self {
        self.related_locations.push(related);
        self
    }

    /// Append an IR element reference.
    pub fn element_ref(mut self, element_ref: impl Into<String>) -> Self {
        self.element_refs.push(element_ref.into());
        self
    }

    /// Append a requirement reference.
    pub fn requirement_ref(mut self, requirement_ref: impl Into<String>) -> Self {
        self.requirement_refs.push(requirement_ref.into());
        self
    }

    /// Set the fix hint.
    pub fn remediation(mut self, hint: impl Into<String>) -> Self {
        self.remediation_hint = Some(hint.into());
        self
    }

    /// Set the source artifact reference.
    pub fn source_artifact(mut self, artifact: impl Into<String>) -> Self {
        self.source_artifact_ref = Some(artifact.into());
        self
    }

    /// Finish construction.
    pub fn build(self) -> Diagnostic {
        Diagnostic {
            code: self.code,
            severity: self.severity,
            category: self.code.category(),
            message: self.message,
            primary_location: self.primary_location,
            related_locations: self.related_locations,
            element_refs: self.element_refs,
            requirement_refs: self.requirement_refs,
            remediation_hint: self.remediation_hint,
            source_artifact_ref: self.source_artifact_ref,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_populates_all_fields() {
        let diag = Diagnostic::error(
            DiagnosticCode::new(DiagnosticCategory::CrossModel, 4),
            "MSC response is not enabled by the current SDL state",
        )
        .primary_location(SourceLocation::new("generated/msc/tool-flow.msc", 42, 5))
        .element_ref("state:WAITING_TOOL")
        .element_ref("message:TOOL_RESULT")
        .remediation("Add a legal transition or correct the MSC interaction")
        .build();

        assert_eq!(diag.code.to_string(), "ABE-CROSS-004");
        assert_eq!(diag.category, DiagnosticCategory::CrossModel);
        assert!(diag.is_blocking());
        assert_eq!(diag.element_refs.len(), 2);
    }

    #[test]
    fn serializes_to_machine_readable_json() {
        let diag = Diagnostic::error(
            DiagnosticCode::new(DiagnosticCategory::Schema, 1),
            "missing required field",
        )
        .build();
        let json = serde_json::to_string(&diag).expect("serialize diagnostic");
        assert!(json.contains("\"code\":\"ABE-SCHEMA-001\""));
        assert!(json.contains("\"severity\":\"error\""));
        assert!(json.contains("\"category\":\"schema\""));
    }
}

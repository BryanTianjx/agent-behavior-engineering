//! Request / response DTOs.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Create / import project request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateProjectRequest {
    /// Project identifier.
    pub project_id: String,
    /// Project name.
    pub name: String,
    /// Canonical IR content (optional: import existing IR).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_ir: Option<serde_json::Value>,
}

/// Verification job response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationJobResponse {
    /// Job identifier.
    pub job_id: String,
    /// Whether it passed.
    pub passed: bool,
    /// Diagnostics (JSON-serializable).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<DiagnosticDto>,
}

/// Diagnostic DTO (does not depend on `abe-diagnostics` internals, to keep the API decoupled).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticDto {
    /// Diagnostic code.
    pub code: String,
    /// Severity level.
    pub severity: String,
    /// Category.
    pub category: String,
    /// Message.
    pub message: String,
    /// Element reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub element_refs: Vec<String>,
}

/// Job query response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobResponse {
    /// Job identifier.
    pub job_id: String,
    /// Job status: `queued` / `running` / `succeeded` / `failed`.
    pub status: String,
    /// Result artifact reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_ref: Option<String>,
    /// Diagnostics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<DiagnosticDto>,
}

/// Construct a DTO from diagnostics.
pub fn diagnostic_to_dto(d: &abe_diagnostics::Diagnostic) -> DiagnosticDto {
    DiagnosticDto {
        code: d.code.to_string(),
        severity: d.severity.as_str().to_string(),
        category: d.category.as_str().to_string(),
        message: d.message.clone(),
        element_refs: d.element_refs.clone(),
    }
}

/// Convert a project identifier string into a stable identifier.
pub fn parse_project_id(raw: &str) -> Result<StableId, String> {
    StableId::new(format!("project:{raw}")).map_err(|e| e.to_string())
}

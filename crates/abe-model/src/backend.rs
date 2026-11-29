//! Backend plugin interface contract (ABE-ENG-001 §8.1, §8.2).

use serde::{Deserialize, Serialize};

use abe_core::FeatureSet;
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;

use crate::artifact::{ModelArtifact, ModelDocument};

/// Backend capability: each capability is declared **independently**.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendCapability {
    /// Supports generating a model from the IR.
    Generate,
    /// Supports parsing a model.
    Parse,
    /// Supports round-trip (generate → parse → equivalence).
    RoundTrip,
}

/// Backend descriptor.
///
/// Must declare backend_id, backend_version, supported_language_version,
/// supported / unsupported IR features, mapping types, each capability, external tool
/// version and resource limits, diagnostic location support, determinism level, and
/// known semantic losses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendDescriptor {
    /// Backend identifier.
    pub backend_id: String,
    /// Backend version.
    pub backend_version: String,
    /// Supported language / format version.
    pub supported_language_version: String,
    /// Supported IR features.
    pub supported_ir_features: FeatureSet,
    /// Explicitly unsupported IR features.
    pub unsupported_features: FeatureSet,
    /// Mapping types (lossless / refinement / projection / approximation).
    pub mapping_types: Vec<String>,
    /// Independently declared capabilities.
    pub capabilities: Vec<BackendCapability>,
    /// External tool name (`None` if there is no external tool).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool: Option<String>,
    /// External tool version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool_version: Option<String>,
    /// Execution mode.
    pub execution_mode: String,
    /// Resource limit description.
    pub resource_limits: String,
    /// Whether diagnostic location support is available.
    pub supports_diagnostic_locations: bool,
    /// Determinism level.
    pub determinism: String,
    /// Known semantic losses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_semantic_losses: Vec<String>,
}

impl BackendDescriptor {
    /// Whether the given capability is supported.
    pub fn supports(&self, capability: BackendCapability) -> bool {
        self.capabilities.contains(&capability)
    }
}

/// Capability check report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityReport {
    /// Whether fully supported.
    pub supported: bool,
    /// Missing IR features.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_features: Vec<String>,
    /// Diagnostics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// Generation options.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendOptions {
    /// Target file name (without extension).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
    /// Extra options.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<(String, String)>,
}

/// Parse options.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseOptions {
    /// Backend version used for parsing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend_version: Option<String>,
}

/// Generated artifact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedArtifact {
    /// Artifact.
    pub artifact: ModelArtifact,
    /// Transformation diagnostics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// Model validation report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    /// Whether it passed.
    pub passed: bool,
    /// Diagnostics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// Backend plugin interface.
///
/// External tools are always integrated through an Adapter that pins the version and
/// provides capability declaration, timeout, resource limit, diagnostics normalization,
/// and reproducibility metadata.
pub trait ModelBackend: Send + Sync {
    /// Return the descriptor.
    fn descriptor(&self) -> BackendDescriptor;

    /// Check whether this Backend supports the given IR.
    fn check_capabilities(&self, ir: &CanonicalIrPackage) -> CapabilityReport;

    /// Generate a model from the IR.
    fn generate(
        &self,
        ir: &CanonicalIrPackage,
        options: &BackendOptions,
    ) -> Result<GeneratedArtifact, Vec<Diagnostic>>;

    /// Parse a model into the internal AST.
    fn parse(
        &self,
        input: &ModelArtifact,
        options: &ParseOptions,
    ) -> Result<ModelDocument, Vec<Diagnostic>>;

    /// Validate a model.
    fn validate(&self, model: &ModelDocument) -> Result<ValidationReport, Vec<Diagnostic>>;
}

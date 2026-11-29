//! Visualization layer contract (third layer).
//!
//! Per the layering principle of ABE-ENG-001 §3 and §8.2: **the modeling method's native
//! format is the authoritative artifact, and visualization artifacts are always derived
//! views (`Projection`)**.
//!
//! Key constraints:
//! - visualization output **must not** replace the native format as the source of truth;
//! - a visualization backend **must** declare the semantics it cannot express
//!   (`known_semantic_losses`) and must not silently drop semantics because the
//!   visualization tool is not expressive enough (ABE-ENG-001 §17 risk "model
//!   transformation pseudo-lossless / wrong guarantee");
//! - visualization artifacts **must not** enter the Runtime Contract / Evidence /
//!   Conformance chain (ABE-ENG-001 §7.2, §7.3).
//!
//! Views and data sources (ABE-VIS-001 §9 Phase 1, §14):
//! - IR-derived views: `sequence` / `state` / `flowchart` / `activity` / `workflow`;
//!   nodes carry `ir_element_ref` and can be resolved in the Canonical IR;
//! - engineering-facts-derived views: `architecture` / `dependency`, reusing the
//!   machine-readable dependency facts of `abe_core::architecture` without a separate
//!   derivation.

#![forbid(unsafe_code)]

pub mod dependency;
pub mod diagram;
pub mod export;
pub mod mermaid;

pub use diagram::{
    DiagramArtifact, DiagramEdge, DiagramEdgeRelation, DiagramNode, DiagramNodeType,
    DiagramTraceIndex,
};
pub use export::{export_diagram, ExportFormat, ExportedFile};
pub use mermaid::MermaidBackend;

use serde::{Deserialize, Serialize};

use abe_core::FeatureSet;
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;

use crate::artifact::ModelArtifact;

/// Visualization view kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    /// Sequence / interaction view (IR `actors` + `messages`).
    Sequence,
    /// State machine view (IR `states` + `transitions`).
    State,
    /// Flowchart view (IR states + actions + transitions).
    Flowchart,
    /// Activity view (IR `actions` + declaration order).
    Activity,
    /// Workflow view (IR `workflows` + `actions`).
    Workflow,
    /// Architecture view (crate layers + dependencies, from engineering facts).
    Architecture,
    /// Dependency view (crate → crate dependencies, from engineering facts).
    Dependency,
}

impl ViewKind {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            ViewKind::Sequence => "sequence",
            ViewKind::State => "state",
            ViewKind::Flowchart => "flowchart",
            ViewKind::Activity => "activity",
            ViewKind::Workflow => "workflow",
            ViewKind::Architecture => "architecture",
            ViewKind::Dependency => "dependency",
        }
    }

    /// Parse from a machine-readable name.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::all().into_iter().find(|view| view.as_str() == raw)
    }

    /// All views (fixed order).
    pub fn all() -> [ViewKind; 7] {
        [
            ViewKind::Sequence,
            ViewKind::State,
            ViewKind::Flowchart,
            ViewKind::Activity,
            ViewKind::Workflow,
            ViewKind::Architecture,
            ViewKind::Dependency,
        ]
    }

    /// Whether this is an IR-derived view (the other views come from engineering facts).
    pub fn is_ir_derived(&self) -> bool {
        !matches!(self, ViewKind::Architecture | ViewKind::Dependency)
    }
}

impl std::fmt::Display for ViewKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Visualization backend descriptor.
///
/// Fields align with the §8.2 `BackendDescriptor`, with additional emphasis on the
/// visualization-specific obligations to declare "derived view" and "semantic losses".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualizationDescriptor {
    /// Backend identifier.
    pub visualization_id: String,
    /// Backend version.
    pub visualization_version: String,
    /// Supported view kinds.
    pub supported_views: Vec<ViewKind>,
    /// Supported IR features.
    pub supported_ir_features: FeatureSet,
    /// Semantics that cannot be expressed (**must** be declared explicitly).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_semantic_losses: Vec<String>,
    /// Output file extension.
    pub file_extension: String,
    /// Whether this is a derived view (always `true`: visualization is not the source of truth).
    pub is_derived_view: bool,
}

/// Visualization backend interface.
///
/// It is parallel to `ModelBackend` (native formats); the two produce different artifacts:
/// `ModelBackend` produces the authoritative model, `VisualizationBackend` produces
/// derived views.
pub trait VisualizationBackend: Send + Sync {
    /// Return the descriptor.
    fn descriptor(&self) -> VisualizationDescriptor;

    /// Render the given view.
    fn render(
        &self,
        ir: &CanonicalIrPackage,
        view: ViewKind,
    ) -> Result<ModelArtifact, Vec<Diagnostic>>;
}

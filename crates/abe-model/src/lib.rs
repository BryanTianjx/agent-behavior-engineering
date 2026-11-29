//! `abe-model` - internal model AST, artifact abstractions, plugin interface contract, and visualization layer contract.
//!
//! Layering (ABE-ENG-001 §3):
//! - `ModelBackend` produces the **native-format** authoritative model (MSC / SDL / BPMN ...);
//! - `VisualizationBackend` produces **derived views** (lightweight visualizations such as Mermaid).
//!
//! Visualization artifacts are always `Projection` mappings and **must not** replace the native format as the source of truth.
//! Constraint (ABE-ENG-001 §5): **do not** expose third-party tool private ASTs.

#![forbid(unsafe_code)]

pub mod artifact;
pub mod ast;
pub mod backend;
pub mod process;
pub mod verifier;
pub mod visualization;

pub use artifact::{ModelArtifact, ModelArtifactKind, ModelDocument};
pub use ast::{InteractionNode, ModelAst, ModelNode, ModelNodeKind, StateNode, TransitionNode};
pub use backend::{
    BackendCapability, BackendDescriptor, BackendOptions, CapabilityReport, GeneratedArtifact,
    ModelBackend, ParseOptions, ValidationReport,
};
pub use verifier::{
    CounterExample, CounterExampleStep, FormalArtifact, FormalVerifier, Property,
    VerificationLimits, VerificationOutcome, VerificationReport, VerifierDescriptor,
    COUNTEREXAMPLE_SCHEMA, UNENCODED_MODEL_DISCLOSURE,
};
pub use visualization::{
    export_diagram, DiagramArtifact, DiagramEdge, DiagramEdgeRelation, DiagramNode,
    DiagramNodeType, DiagramTraceIndex, ExportFormat, ExportedFile, MermaidBackend, ViewKind,
    VisualizationBackend, VisualizationDescriptor,
};

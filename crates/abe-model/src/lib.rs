//! `abe-model` — 内部模型 AST、产物抽象、插件接口契约与可视化层契约。
//!
//! 分层（ABE-ENG-001 §3）：
//! - `ModelBackend` 产出**原生格式**的权威模型（MSC / SDL / BPMN …）；
//! - `VisualizationBackend` 产出**派生视图**（Mermaid 等轻量级可视化）。
//!
//! 可视化产物恒为 `Projection` 映射，**不得**取代原生格式成为事实来源。
//! 约束（ABE-ENG-001 §5）：**不**暴露第三方工具的私有 AST。

#![forbid(unsafe_code)]

pub mod artifact;
pub mod ast;
pub mod backend;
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

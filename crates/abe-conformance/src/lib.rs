//! `abe-conformance` — Event trace normalization, allowed-behavior comparison, and conformance reporting.
//!
//! Conformance results must distinguish four states (ABE-ADR-009):
//! `CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` / `INCONCLUSIVE`.
//!
//! Constraint (ABE-ENG-001 §5): this crate does **not** replace the integrating party's Completion Authority.

#![forbid(unsafe_code)]

pub mod analysis;
pub mod assurance_view;
pub mod collector;
pub mod durable_execution;
pub mod element_ref;
pub mod events;
pub mod generic_adapter;
pub mod payload;
pub mod provenance;
pub mod report;
pub mod runtime;
pub mod security_view;
pub mod timeline;
pub mod trace;
pub mod trace_view;

pub use abe_core::CapabilityScope;
pub use analysis::{
    analyze, compare_executions, AnalysisFinding, AnalysisOutcome, BehaviorAnalysis, CoverageGap,
    CoverageMetric, CoverageMetricReport, CoverageReport, DesignRuntimeComparison, OutcomeCounts,
    RegressionReport, RegressionVerdict, ANALYSIS_RULE_SET_VERSION,
};
pub use assurance_view::{
    assurance_view, AssuranceConclusion, AssuranceEvidenceItem, AssuranceInputs,
    AssuranceRequirementStatus, AssuranceView, FormalCheckResult, ASSURANCE_VIEW_RULE_SET_VERSION,
};
pub use durable_execution::{
    Attempt, AttemptStatus, Checkpoint, DurableEngine, DurableViolation, ExecutionInstance,
    ExternalEffect, ReconciliationResult,
};
pub use element_ref::{ElementRefResolver, RefOutcome, RefResolution};
pub use events::{RuntimeEvent, RuntimeEventKind};
pub use generic_adapter::{GenericAdapter, GENERIC_POLICY_VERSION};
pub use payload::{DirectoryPayloadRepository, InlinePayloadRepository};
pub use provenance::{ChainLink, ChainStageIds, ChainVerdict, LinkSourceKind, ProvenanceChain};
pub use report::{
    ConformanceEngine, ConformanceReport, ConformanceStatus, EvidenceIntegrityStatus,
    PayloadRepository, Violation, ViolationKind,
};
pub use runtime::{
    AdapterContractBinding, AdapterDecision, AdapterEventCollector, AdapterHealth,
    ContractVerificationEvidence, ContractVerifier, DispatchDecision, ExecutionOutcome,
    ExecutionReconciler, InterceptionResult, NoopAdapter, NoopToolExecutor, ReferenceRuntime,
    RejectionReason, RuntimeAdapter, RuntimeState, ToolExecutor, ADAPTER_PROTOCOL_VERSION,
};
pub use security_view::{
    security_view, AuthorizationBasis, AuthorizationDecision, AuthorizationVerdict, SecurityView,
    SecurityViolation, SECURITY_VIEW_RULE_SET_VERSION,
};
pub use trace::{
    reconstruct_execution_timelines, reconstruct_with_engine, reconstruct_with_engine_and_payloads,
    CollectedEvent, CollectionBatch, ExecutionTimeline, ReferenceRuntimeSource,
    RuntimeEventCollector, RuntimeEventSource, TimelineEntry,
};
pub use trace_view::{
    render_runtime_view, render_runtime_views, RuntimeView, RuntimeViewKind,
    RUNTIME_VIEW_RULE_SET_VERSION,
};

//! `abe-conformance` — 事件轨迹归一化、允许行为比较与符合性报告。
//!
//! Conformance 结果必须区分四种状态（ABE-ADR-009）：
//! `CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` / `INCONCLUSIVE`。
//!
//! 约束（ABE-ENG-001 §5）：本 crate **不**取代接入方的 Completion Authority。

#![forbid(unsafe_code)]

pub mod analysis;
pub mod assurance_view;
pub mod events;
pub mod payload;
pub mod report;
pub mod runtime;
pub mod security_view;
pub mod timeline;
pub mod trace;
pub mod trace_view;

pub use analysis::{
    analyze, compare_executions, AnalysisFinding, AnalysisOutcome, BehaviorAnalysis, CoverageGap,
    CoverageMetric, CoverageMetricReport, CoverageReport, DesignRuntimeComparison, OutcomeCounts,
    RegressionReport, RegressionVerdict, ANALYSIS_RULE_SET_VERSION,
};
pub use assurance_view::{
    assurance_view, AssuranceConclusion, AssuranceEvidenceItem, AssuranceInputs,
    AssuranceRequirementStatus, AssuranceView, FormalCheckResult, ASSURANCE_VIEW_RULE_SET_VERSION,
};
pub use events::{RuntimeEvent, RuntimeEventKind};
pub use payload::{DirectoryPayloadRepository, InlinePayloadRepository};
pub use report::{
    ConformanceEngine, ConformanceReport, ConformanceStatus, PayloadRepository, Violation,
    ViolationKind,
};
pub use runtime::{
    DispatchDecision, NoopToolExecutor, ReferenceRuntime, RejectionReason, RuntimeState,
    ToolExecutor,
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

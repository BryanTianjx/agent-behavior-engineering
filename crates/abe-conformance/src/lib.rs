//! `abe-conformance` — 事件轨迹归一化、允许行为比较与符合性报告。
//!
//! Conformance 结果必须区分四种状态（ABE-ADR-009）：
//! `CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` / `INCONCLUSIVE`。
//!
//! 约束（ABE-ENG-001 §5）：本 crate **不**取代接入方的 Completion Authority。

#![forbid(unsafe_code)]

pub mod events;
pub mod payload;
pub mod report;
pub mod runtime;
pub mod timeline;

pub use events::{RuntimeEvent, RuntimeEventKind};
pub use payload::{DirectoryPayloadRepository, InlinePayloadRepository};
pub use report::{
    ConformanceEngine, ConformanceReport, ConformanceStatus, PayloadRepository, Violation,
};
pub use runtime::{
    DispatchDecision, NoopToolExecutor, ReferenceRuntime, RejectionReason, RuntimeState,
    ToolExecutor,
};

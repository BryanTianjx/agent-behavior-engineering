//! `abe-ir` — Canonical Behavior IR。
//!
//! Canonical IR 是 ABE 的**唯一权威行为语义来源**（ABE-ADR-001）。MSC / SDL / BPMN
//! 等外部模型只是派生视图或受控细化模型。
//!
//! 约束（ABE-ENG-001 §5）：本 crate 提供 IR 类型、引用、规范化和序列化入口，
//! **不**执行验证器，也**不**调用外部命令。

#![forbid(unsafe_code)]

pub mod package;
pub mod reference;
pub mod transition;

pub use package::CanonicalIrPackage;
pub use reference::{ElementRef, ElementRefKind, TraceLink};
pub use transition::{BehaviorTransition, TransitionTrigger};

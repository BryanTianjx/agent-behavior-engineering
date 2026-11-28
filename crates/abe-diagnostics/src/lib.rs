//! `abe-diagnostics` — 诊断、源码定位与关联位置。
//!
//! 依据 ABE-ENG-001 §10，本 crate 负责诊断的**结构**：代码、严重级别、类别、
//! 消息、定位、关联元素与修复提示。它**不**判断业务是否可发布——那属于
//! `abe-validator` 与上层门禁逻辑。

#![forbid(unsafe_code)]

pub mod code;
pub mod diagnostic;
pub mod span;

pub use code::{DiagnosticCategory, DiagnosticCode};
pub use diagnostic::{Diagnostic, DiagnosticBuilder};
pub use span::{RelatedLocation, SourceLocation, SourceSpan};

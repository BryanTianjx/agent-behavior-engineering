//! `abe-compiler` — 把通过门禁的 IR 编译为 Runtime Contract。
//!
//! 约束（ABE-ENG-001 §5、§12.3）：
//! - **不**执行 ToolCall；
//! - 只允许从**验证通过**的 IR 生成发布级 Contract；
//! - Contract 中的每个 Action / Transition 必须能追溯到 IR `element_id`。

#![forbid(unsafe_code)]

pub mod compiler;
pub mod gate;

pub use compiler::{CompilationResult, Compiler};
pub use gate::{CompilationGate, GateDecision};

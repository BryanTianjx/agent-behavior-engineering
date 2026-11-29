//! `abe-compiler` — compile gate-approved IR into a Runtime Contract.
//!
//! Constraints (ABE-ENG-001 §5, §12.3):
//! - **Do not** execute ToolCalls;
//! - Only generate release-grade Contracts from **verification-passed** IR;
//! - Every Action / Transition in the Contract must be traceable to an IR `element_id`.

#![forbid(unsafe_code)]

pub mod compiler;
pub mod gate;

pub use compiler::{CompilationResult, Compiler};
pub use gate::{CompilationGate, GateDecision};

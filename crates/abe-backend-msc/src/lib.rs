//! `abe-backend-msc` — IR ↔ MSC subset generation / parsing adapter.
//!
//! MSC (Message Sequence Chart) is the primary backend for **interaction behavior**.
//! Constraint (ABE-ENG-001 §5): this crate **does not** define Canonical IR semantics.

#![forbid(unsafe_code)]

pub mod generator;
pub mod parser;

pub use generator::{MscBackend, MSC_SUBSET_VERSION};
pub use parser::parse_msc;

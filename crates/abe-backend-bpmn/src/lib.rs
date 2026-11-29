//! `abe-backend-bpmn` — IR ↔ BPMN 2.0 XML subset conversion.
//!
//! Constraints (ABE-ENG-001 §5):
//! - **do not** treat BPMN as the sole cross-platform source of truth for processes;
//! - declare the supported element subset and extension fields.

#![forbid(unsafe_code)]

pub mod generator;
pub mod parser;

pub use generator::{BpmnBackend, BPMN_SUBSET_VERSION};
pub use parser::parse_bpmn;

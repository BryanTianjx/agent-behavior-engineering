//! `abe-schema` — JSON Schema loading, version selection, and structural validation.
//!
//! Schema validation and semantic validation are **separated** (ABE-ENG-001 §4): this crate only handles the structural layer,
//! cross-object semantic rules belong to `abe-validator`.

#![forbid(unsafe_code)]

pub mod compat;
pub mod loader;
pub mod registry;
pub mod validate;

pub use compat::{ReportVerification, SchemaDiff, SchemaRef, REPORT_FORMAT};
pub use loader::{SchemaLoader, SchemaSource};
pub use registry::{SchemaRegistry, SchemaVersion};
pub use validate::{SchemaValidator, StructuralValidationReport};

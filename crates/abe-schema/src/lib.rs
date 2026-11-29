//! `abe-schema` — JSON Schema 加载、版本选择与结构校验。
//!
//! Schema 校验与语义校验**分离**（ABE-ENG-001 §4）：本 crate 只负责结构层，
//! 跨对象语义规则属于 `abe-validator`。

#![forbid(unsafe_code)]

pub mod compat;
pub mod loader;
pub mod registry;
pub mod validate;

pub use compat::{ReportVerification, SchemaDiff, SchemaRef, REPORT_FORMAT};
pub use loader::{SchemaLoader, SchemaSource};
pub use registry::{SchemaRegistry, SchemaVersion};
pub use validate::{SchemaValidator, StructuralValidationReport};

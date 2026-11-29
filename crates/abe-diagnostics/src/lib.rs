//! `abe-diagnostics` — diagnostics, source spans, and related locations.
//!
//! Per ABE-ENG-001 §10, this crate owns the **structure** of diagnostics: code, severity, category,
//! message, span, related elements, and fix hints. It does **not** decide whether a business is releasable; that belongs to
//! `abe-validator` and the upper-layer gate logic.

#![forbid(unsafe_code)]

pub mod code;
pub mod diagnostic;
pub mod span;

pub use code::{DiagnosticCategory, DiagnosticCode};
pub use diagnostic::{Diagnostic, DiagnosticBuilder};
pub use span::{RelatedLocation, SourceLocation, SourceSpan};

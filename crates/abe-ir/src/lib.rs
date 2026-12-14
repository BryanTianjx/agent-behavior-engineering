//! `abe-ir` — Canonical Behavior IR.
//!
//! Canonical IR is ABE's **single authoritative source of behavioral semantics** (ABE-ADR-001). MSC / SDL / BPMN
//! and other external models are only derived views or controlled refinement models.
//!
//! Constraint (ABE-ENG-001 §5): this crate provides IR types, references, canonicalization, and serialization entry points;
//! it does **not** run validators and does **not** invoke external commands.

#![forbid(unsafe_code)]

pub mod package;
pub mod reference;
pub mod transition;

pub use package::CanonicalIrPackage;
pub use reference::{validate_trace_links, ElementRef, ElementRefKind, TraceLink};
pub use transition::{BehaviorTransition, TransitionTrigger};

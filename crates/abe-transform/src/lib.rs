//! `abe-transform` — transformation rules, mapping manifests, and loss / assumption records.
//!
//! Every transformation must declare its mapping type (Lossless Mapping / Refinement / Projection /
//! Approximation), assumptions, and semantic loss (ABE-ARCH-001 §8).
//! Constraint (ABE-ENG-001 §5): **never** discard semantics implicitly.

#![forbid(unsafe_code)]

pub mod manifest;
pub mod rules;

pub use manifest::{MappingManifest, MappingRecord, MappingType, SemanticLoss};
pub use rules::{TransformationRule, TransformationRuleSet};

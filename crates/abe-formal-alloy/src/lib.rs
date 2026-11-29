//! `abe-formal-alloy` — relational model projection, Analyzer invocation, and result normalization.
//!
//! Constraints (ABE-ENG-001 §5): does **not** perform authorized execution.
//! The external Analyzer runs as a restricted subprocess with a pinned version, timeout, and resource limits.

#![forbid(unsafe_code)]

pub mod counterexample;
pub mod projector;
pub mod runner;
pub mod toolchain;
pub mod verifier;

pub use counterexample::{parse_output, write_archive};
pub use projector::{
    project_to_alloy, AlloyActionMapping, AlloyInvariantMapping, AlloyProjection,
    AlloyStateMapping, OMITTED_SEMANTICS,
};
pub use runner::{AlloyLaunch, AlloyOutcome, AlloyRunner};
pub use verifier::{AlloyVerifier, ALLOY_SUPPORTED_PROPERTY_TYPES};

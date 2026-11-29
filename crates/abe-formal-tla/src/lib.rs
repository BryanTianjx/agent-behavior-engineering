//! `abe-formal-tla` — property projection, TLC invocation, and counterexample parsing.
//!
//! Constraints (ABE-ENG-001 §5, §11):
//! - does **not** claim that properties of the unmodelled environment have been proved;
//! - the external tool runs as a restricted subprocess: pinned version, timeout, memory, and network limits;
//! - `UNKNOWN` / `TIMEOUT` **must not** be mapped to a pass.

#![forbid(unsafe_code)]

pub mod counterexample;
pub mod projector;
pub mod runner;
pub mod toolchain;
pub mod verifier;

pub use counterexample::{parse_output, write_archive};
pub use projector::{
    declared_module_name, module_name, project_to_tla, TlaActionMapping, TlaInvariantMapping,
    TlaProjection, TlaStateMapping, OMITTED_SEMANTICS,
};
pub use runner::{tlc_config, MaterializedTla, TlcLaunch, TlcOutcome, TlcRunner};
pub use verifier::{TlaVerifier, TLA_SUPPORTED_PROPERTY_TYPES};

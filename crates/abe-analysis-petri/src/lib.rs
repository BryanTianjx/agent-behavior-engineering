//! `abe-analysis-petri` — Petri net projection and reachability / deadlock analysis adapter.
//!
//! The first phase supports ordinary P/T nets; colored nets and timed Petri nets are deferred (ABE-ENG-001 §4).
//! Constraint (ABE-ENG-001 §5): **not** a general-purpose Runtime Scheduler.
//!
//! Module layout:
//! - [`net`]: net structure, markings, and firing semantics;
//! - [`projection`]: Canonical IR → P/T net projection (including explicitly omitted semantic dimensions);
//! - [`analysis`]: marking graph reachability and deadlock analysis (bounded exploration; truncation means the verdict is incomplete);
//! - [`verifier`]: `FormalVerifier` adapter for use by `abe verify --verifier petri`.
//!
//! Verdict semantics (ABE-ENG-001 §8.3): when exploration is truncated, the verdict is `UNKNOWN`,
//! **must not** treat "no counterexample found" as "proven".

#![forbid(unsafe_code)]

pub mod analysis;
pub mod net;
pub mod projection;
pub mod verifier;

pub use analysis::{DeadlockReport, PetriAnalyzer, ReachabilityReport, DEFAULT_MAX_MARKINGS};
pub use net::{Marking, PetriNet, PetriPlace, PetriTransition};
pub use projection::{project_to_petri_net, OMITTED_SEMANTICS};
pub use verifier::{PetriVerifier, PETRI_SUPPORTED_PROPERTY_TYPES};

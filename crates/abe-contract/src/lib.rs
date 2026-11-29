//! `abe-contract` — Runtime Contract types, Schema, and compatibility checks.
//!
//! A Runtime Contract is the **immutable release artifact** ABE hands to the integrating Runtime:
//! it describes only allowed behavior and constraints and **does not** carry ready-to-use secrets or Capability Tokens
//! (ABE-ENG-001 §7.2, §11).
//!
//! Constraint (ABE-ENG-001 §5): this crate is **not** responsible for actual Runtime enforcement.

#![forbid(unsafe_code)]

pub mod compatibility;
pub mod contract;

pub use compatibility::{CompatibilityReport, RuntimeCompatibility};
pub use contract::{
    ActionConstraint, CapabilityRequirement, ContractAction, ContractState, ContractTransition,
    EvidenceBinding, ProhibitedBehavior, RetryTimeoutPolicy, RuntimeContract,
};

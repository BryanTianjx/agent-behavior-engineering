//! `abe-core` — the ABE stable foundation type layer.
//!
//! This crate only provides foundation abstractions shared across layers: stable identifiers, versions, feature sets, severity levels,
//! general errors, and digest utilities. It carries **no** business domain models and depends on **no** external tools.
//!
//! Per ABE-ENG-001 §5: `abe-core` is forbidden from taking on concrete business domain models or external tool logic.

#![forbid(unsafe_code)]

pub mod architecture;
pub mod capability_scope;
pub mod digest;
pub mod error;
pub mod feature;
pub mod id;
pub mod severity;
pub mod toolpin;
pub mod version;

pub use architecture::{
    layer_of, ArchitectureFacts, CrateFacts, CRATE_LAYERS, FORBIDDEN_IN_DOMAIN,
    WORKSPACE_CRATE_COUNT,
};
pub use capability_scope::CapabilityScope;
pub use digest::{Digest, DigestAlgorithm};
pub use error::{Error, Result};
pub use feature::FeatureSet;
pub use id::StableId;
pub use severity::Severity;
pub use toolpin::ToolPin;
pub use version::Version;

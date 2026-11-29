//! Foundation-layer error types.

use thiserror::Error;

/// General error for `abe-core`.
///
/// Foundation-layer errors only describe an "unable to complete a foundation abstraction operation" condition; they do not carry domain diagnostics;
/// for domain diagnostics see `abe-diagnostics`.
#[derive(Debug, Error)]
pub enum Error {
    /// The identifier does not satisfy the `StableId` constraints.
    #[error("invalid stable id `{value}`: {reason}")]
    InvalidId { value: String, reason: &'static str },

    /// The version string cannot be parsed as a semantic version.
    #[error("invalid version `{value}`: {reason}")]
    InvalidVersion { value: String, reason: String },

    /// The requested Schema version is not supported by the current implementation.
    #[error("unsupported schema version `{0}`")]
    UnsupportedSchemaVersion(String),

    /// Underlying IO failure.
    #[error("io error: {0}")]
    Io(String),

    /// Serialization / deserialization failure.
    #[error("serialization error: {0}")]
    Serialization(String),

    /// Other unclassified error.
    #[error("{0}")]
    Other(String),
}

/// Unified return type for the foundation layer.
pub type Result<T> = std::result::Result<T, Error>;

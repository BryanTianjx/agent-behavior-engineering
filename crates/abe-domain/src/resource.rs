//! Resource declarations.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Resource kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// Read-only data source.
    ReadOnlyData,
    /// Writable data source.
    MutableData,
    /// Compute resource.
    Compute,
    /// External service.
    Service,
    /// Credential (reference only; inline values are not allowed).
    Credential,
}

/// Resources accessible to the behavior.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resource {
    /// Resource identifier.
    pub resource_id: StableId,
    /// Resource kind.
    pub kind: ResourceKind,
    /// Resource location (URI or logical name).
    pub locator: String,
    /// Whether it is read-only.
    pub read_only: bool,
}

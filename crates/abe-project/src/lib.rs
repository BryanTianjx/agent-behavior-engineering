//! `abe-project` — project packages, manifests, artifact graphs, and project versions.
//!
//! Constraint (ABE-ENG-001 §5): this crate does **not** handle low-level SQL directly;
//! it only describes the structure of project packages and artifact relationships.

#![forbid(unsafe_code)]

pub mod manifest;
pub mod package;

pub use manifest::{
    ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest, RequiredCheck,
    ToolchainVersions,
};
pub use package::{ArtifactGraph, ArtifactNode, ProjectPackage};

//! `abe-project` — 项目包、manifest、artifact graph 与项目版本。
//!
//! 约束（ABE-ENG-001 §5）：本 crate **不**直接处理底层 SQL；
//! 它只描述项目包的结构与产物关系。

#![forbid(unsafe_code)]

pub mod manifest;
pub mod package;

pub use manifest::{
    ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest, RequiredCheck,
    ToolchainVersions,
};
pub use package::{ArtifactGraph, ArtifactNode, ProjectPackage};

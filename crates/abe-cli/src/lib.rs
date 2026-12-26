//! `abe-cli` -- command parsing, workflow orchestration and human-readable output.
//!
//! Constraint (ABE-ENG-001 §5): must **not** duplicate core business logic;
//! commands are only responsible for parsing arguments, calling library functions and rendering results.
//!
//! The CLI command baseline is in ABE-ENG-001 §9.1:
//! `init` / `validate` / `model generate` / `model check` / `verify` /
//! `compile` / `conformance` / `report`。

#![forbid(unsafe_code)]

pub mod commands;
pub mod output;
pub mod runtime_hermes;
pub mod workspace;

pub use commands::{Cli, Command};
pub use output::{render_diagnostics, render_json};
pub use workspace::{BundleRequest, WorkspaceBundle, BUNDLE_SCHEMA_VERSION};

//! `abe-cli` — 命令解析、工作流编排与人类可读输出。
//!
//! 约束（ABE-ENG-001 §5）：**不**复制核心业务逻辑；
//! 命令只负责解析参数、调用库函数并渲染结果。
//!
//! CLI 命令基线见 ABE-ENG-001 §9.1：
//! `init` / `validate` / `model generate` / `model check` / `verify` /
//! `compile` / `conformance` / `report`。

#![forbid(unsafe_code)]

pub mod commands;
pub mod output;
pub mod workspace;

pub use commands::{Cli, Command};
pub use output::{render_diagnostics, render_json};
pub use workspace::{BundleRequest, WorkspaceBundle, BUNDLE_SCHEMA_VERSION};

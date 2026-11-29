//! `abe-formal-tla` — 性质投影、TLC 调用与反例解析。
//!
//! 约束（ABE-ENG-001 §5、§11）：
//! - **不**声称未建模环境性质已被证明；
//! - 外部工具以受限子进程运行：固定版本、超时、内存与网络限制；
//! - `UNKNOWN` / `TIMEOUT` **不得**映射为通过。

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

//! `abe-formal-alloy` — 关系模型投影、Analyzer 调用与结果归一化。
//!
//! 约束（ABE-ENG-001 §5）：**不承担**授权执行。
//! 外部 Analyzer 以受限子进程运行，版本固定，带超时与资源限制。

#![forbid(unsafe_code)]

pub mod counterexample;
pub mod projector;
pub mod runner;
pub mod toolchain;
pub mod verifier;

pub use counterexample::{parse_output, write_archive};
pub use projector::{
    project_to_alloy, AlloyActionMapping, AlloyInvariantMapping, AlloyProjection,
    AlloyStateMapping, OMITTED_SEMANTICS,
};
pub use runner::{AlloyLaunch, AlloyOutcome, AlloyRunner};
pub use verifier::{AlloyVerifier, ALLOY_SUPPORTED_PROPERTY_TYPES};

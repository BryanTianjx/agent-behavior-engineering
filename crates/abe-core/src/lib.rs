//! `abe-core` — ABE 稳定基础类型层。
//!
//! 本 crate 只提供跨层共享的基础抽象：稳定标识、版本、特性集合、严重级别、
//! 通用错误与摘要工具。它**不**承载任何业务领域模型，也**不**依赖任何外部工具。
//!
//! 依据 ABE-ENG-001 §5：`abe-core` 禁止承担具体业务领域模型和外部工具逻辑。

#![forbid(unsafe_code)]

pub mod architecture;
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
pub use digest::{Digest, DigestAlgorithm};
pub use error::{Error, Result};
pub use feature::FeatureSet;
pub use id::StableId;
pub use severity::Severity;
pub use toolpin::ToolPin;
pub use version::Version;

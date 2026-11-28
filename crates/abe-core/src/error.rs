//! 基础层错误类型。

use thiserror::Error;

/// `abe-core` 通用错误。
///
/// 基础层错误只描述“无法完成一次基础抽象操作”，不承载领域诊断；
/// 领域诊断见 `abe-diagnostics`。
#[derive(Debug, Error)]
pub enum Error {
    /// 标识不满足 `StableId` 约束。
    #[error("invalid stable id `{value}`: {reason}")]
    InvalidId { value: String, reason: &'static str },

    /// 版本字符串无法解析为语义化版本。
    #[error("invalid version `{value}`: {reason}")]
    InvalidVersion { value: String, reason: String },

    /// 请求的 Schema 版本不受当前实现支持。
    #[error("unsupported schema version `{0}`")]
    UnsupportedSchemaVersion(String),

    /// 底层 IO 失败。
    #[error("io error: {0}")]
    Io(String),

    /// 序列化 / 反序列化失败。
    #[error("serialization error: {0}")]
    Serialization(String),

    /// 其他未归类错误。
    #[error("{0}")]
    Other(String),
}

/// 基础层统一返回类型。
pub type Result<T> = std::result::Result<T, Error>;

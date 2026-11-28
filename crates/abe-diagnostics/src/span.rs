//! 源码定位与关联位置。

use serde::{Deserialize, Serialize};

/// 文件内定位（1 基）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceLocation {
    /// 产物或文件引用（相对项目根的路径）。
    pub artifact: String,
    /// 行号（1 基）。
    pub line: u32,
    /// 列号（1 基）。
    pub column: u32,
}

impl SourceLocation {
    /// 构造定位。
    pub fn new(artifact: impl Into<String>, line: u32, column: u32) -> Self {
        Self {
            artifact: artifact.into(),
            line,
            column,
        }
    }
}

/// 源码区间。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceSpan {
    /// 起点。
    pub start: SourceLocation,
    /// 终点（可选）。
    pub end: Option<SourceLocation>,
}

/// 关联位置：与主诊断相关的补充定位。
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RelatedLocation {
    /// 关联位置。
    pub location: SourceLocation,
    /// 关联说明。
    pub message: String,
}

impl RelatedLocation {
    /// 构造关联位置。
    pub fn new(location: SourceLocation, message: impl Into<String>) -> Self {
        Self {
            location,
            message: message.into(),
        }
    }
}

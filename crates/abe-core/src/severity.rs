//! 诊断严重级别。

use serde::{Deserialize, Serialize};

/// 诊断严重级别。
///
/// 顺序即优先级：数值越大越严重。`Error` 级别阻断门禁（ABE-ENG-001 §10）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// 提示信息。
    Hint,
    /// 一般信息。
    Info,
    /// 警告，不阻断但需记录。
    Warning,
    /// 错误，阻断当前门禁。
    Error,
}

impl Severity {
    /// 是否阻断门禁。
    pub fn is_blocking(&self) -> bool {
        matches!(self, Severity::Error)
    }

    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            Severity::Hint => "hint",
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_error_blocks() {
        assert!(Severity::Error.is_blocking());
        assert!(!Severity::Warning.is_blocking());
        assert!(Severity::Error > Severity::Warning);
    }
}

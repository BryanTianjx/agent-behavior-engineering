//! 稳定标识 `StableId`。

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// 标识最大长度上限，防止不可信输入造成资源放大。
pub const MAX_STABLE_ID_LEN: usize = 200;

/// 全局唯一、跨模型可引用的稳定标识。
///
/// 约束（ABE-ARCH-001 §5.1）：
/// - 非空，长度不超过 [`MAX_STABLE_ID_LEN`]；
/// - 字符集限定为 ASCII 字母、数字与 `-` `_` `.` `:`；
/// - 允许 `namespace:local` 形式，命名空间之间以 `:` 分隔。
///
/// 跨模型引用一律基于 `element_id`，不依赖显示名称。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StableId(String);

impl StableId {
    /// 构造并校验稳定标识。
    pub fn new(raw: impl Into<String>) -> Result<Self> {
        let value = raw.into();
        validate(&value)?;
        Ok(Self(value))
    }

    /// 原始字符串。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 命名空间前缀（`namespace:local` 形式中的 `namespace`）。
    pub fn namespace(&self) -> Option<&str> {
        self.0.split_once(':').map(|(ns, _)| ns)
    }

    /// 去掉命名空间后的本地部分。
    pub fn local_part(&self) -> &str {
        match self.0.split_once(':') {
            Some((_, local)) => local,
            None => &self.0,
        }
    }
}

impl fmt::Display for StableId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for StableId {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::new(s)
    }
}

fn validate(value: &str) -> Result<()> {
    if value.is_empty() {
        return Err(Error::InvalidId {
            value: value.to_string(),
            reason: "must not be empty",
        });
    }
    if value.len() > MAX_STABLE_ID_LEN {
        return Err(Error::InvalidId {
            value: value.to_string(),
            reason: "exceeds maximum length",
        });
    }
    if value.trim() != value {
        return Err(Error::InvalidId {
            value: value.to_string(),
            reason: "must not contain surrounding whitespace",
        });
    }
    for ch in value.chars() {
        let ok = ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':');
        if !ok {
            return Err(Error::InvalidId {
                value: value.to_string(),
                reason: "contains a character outside [A-Za-z0-9._:-]",
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_namespaced_identifier() {
        let id = StableId::new("state:WAITING_TOOL").expect("valid id");
        assert_eq!(id.namespace(), Some("state"));
        assert_eq!(id.local_part(), "WAITING_TOOL");
    }

    #[test]
    fn rejects_empty_and_illegal_characters() {
        assert!(StableId::new("").is_err());
        assert!(StableId::new("bad id").is_err());
        assert!(StableId::new("id/with/slash").is_err());
    }

    #[test]
    fn rejects_overlong_identifier() {
        let long = "a".repeat(MAX_STABLE_ID_LEN + 1);
        assert!(StableId::new(long).is_err());
    }
}

//! 语义化版本包装。

use std::fmt;

use semver::Version as SemVer;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// 语义化版本。
///
/// ABE-ENG-001 §15 要求 IR Schema、Behavior、Profile、Backend、Rule Set、
/// Contract、Evidence 等版本对象各自独立演进，因此这里只提供通用版本载体，
/// 不在基础层绑定任何一种版本对象的语义。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Version(SemVer);

impl Version {
    /// 由三段式版本号构造。
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self(SemVer::new(major, minor, patch))
    }

    /// 解析版本字符串。
    pub fn parse(raw: &str) -> Result<Self> {
        SemVer::parse(raw)
            .map(Self)
            .map_err(|e| Error::InvalidVersion {
                value: raw.to_string(),
                reason: e.to_string(),
            })
    }

    /// 底层语义化版本。
    pub fn as_semver(&self) -> &SemVer {
        &self.0
    }

    /// 主版本号。
    pub fn major(&self) -> u64 {
        self.0.major
    }

    /// 次版本号。
    pub fn minor(&self) -> u64 {
        self.0.minor
    }

    /// 修订号。
    pub fn patch(&self) -> u64 {
        self.0.patch
    }

    /// 主版本是否一致（破坏性兼容判定的基础，见 ABE-ENG-001 §15）。
    pub fn same_major(&self, other: &Self) -> bool {
        self.0.major == other.0.major
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::str::FromStr for Version {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares() {
        let v = Version::parse("0.1.0").expect("valid version");
        assert_eq!(v.major(), 0);
        assert_eq!(v.to_string(), "0.1.0");
        assert!(Version::parse("1.0.0")
            .unwrap()
            .same_major(&Version::parse("1.4.2").unwrap()));
    }

    #[test]
    fn rejects_invalid_version() {
        assert!(Version::parse("not-a-version").is_err());
    }
}

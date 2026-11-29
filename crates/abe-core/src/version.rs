//! Semantic version wrapper.

use std::fmt;

use semver::Version as SemVer;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Semantic version.
///
/// ABE-ENG-001 §15 requires IR Schema, Behavior, Profile, Backend, Rule Set,
/// Contract, Evidence, and other version objects to evolve independently, so this only provides a generic version carrier and
/// does not bind the semantics of any one version object at the foundation layer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Version(SemVer);

impl Version {
    /// Construct from a three-part version number.
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self(SemVer::new(major, minor, patch))
    }

    /// Parse a version string.
    pub fn parse(raw: &str) -> Result<Self> {
        SemVer::parse(raw)
            .map(Self)
            .map_err(|e| Error::InvalidVersion {
                value: raw.to_string(),
                reason: e.to_string(),
            })
    }

    /// Underlying semantic version.
    pub fn as_semver(&self) -> &SemVer {
        &self.0
    }

    /// Major version number.
    pub fn major(&self) -> u64 {
        self.0.major
    }

    /// Minor version number.
    pub fn minor(&self) -> u64 {
        self.0.minor
    }

    /// Patch version number.
    pub fn patch(&self) -> u64 {
        self.0.patch
    }

    /// Whether the major versions match (the basis for breaking-compatibility decisions; see ABE-ENG-001 §15).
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

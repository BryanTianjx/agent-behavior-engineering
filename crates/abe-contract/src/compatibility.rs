//! Runtime compatibility declarations and checks.

use serde::{Deserialize, Serialize};

use abe_core::Version;

/// Runtime compatibility declaration.
///
/// A Runtime must declare which Contract Features it actually enforces; **unimplemented constraints must not masquerade as enforced**
/// (ABE-ENG-001 §7.2). This structure therefore explicitly distinguishes "supported" from "actually enforced".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeCompatibility {
    /// Target Runtime identifier.
    pub runtime_id: String,
    /// Lower bound of the supported contract version range (inclusive).
    pub min_contract_version: Version,
    /// Upper bound of the supported contract version range (inclusive).
    pub max_contract_version: Version,
    /// Contract features actually enforced by the Runtime.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enforced_features: Vec<String>,
    /// Contract features the Runtime declares it does **not** enforce.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared_unenforced_features: Vec<String>,
}

impl RuntimeCompatibility {
    /// Whether the Runtime enforces the given feature.
    pub fn enforces(&self, feature: &str) -> bool {
        self.enforced_features.iter().any(|f| f == feature)
    }

    /// Whether a contract version falls within the supported range.
    pub fn accepts_version(&self, contract_version: &Version) -> bool {
        contract_version >= &self.min_contract_version
            && contract_version <= &self.max_contract_version
    }
}

/// Compatibility check result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatibilityReport {
    /// Whether it is compatible.
    pub compatible: bool,
    /// Blocking issues.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocking_issues: Vec<String>,
    /// Advisory issues.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl CompatibilityReport {
    /// Construct a compatibility report.
    pub fn compatible() -> Self {
        Self {
            compatible: true,
            blocking_issues: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Construct an incompatibility report.
    pub fn incompatible(issues: Vec<String>) -> Self {
        Self {
            compatible: false,
            blocking_issues: issues,
            warnings: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_range_is_inclusive() {
        let compat = RuntimeCompatibility {
            runtime_id: "ref-runtime".to_string(),
            min_contract_version: Version::new(0, 1, 0),
            max_contract_version: Version::new(0, 1, 2),
            enforced_features: vec!["state_machine".to_string()],
            declared_unenforced_features: Vec::new(),
        };
        assert!(compat.accepts_version(&Version::new(0, 1, 1)));
        assert!(!compat.accepts_version(&Version::new(0, 2, 0)));
        assert!(compat.enforces("state_machine"));
        assert!(!compat.enforces("evidence"));
    }
}

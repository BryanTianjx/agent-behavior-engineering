//! Runtime 兼容性声明与检查。

use serde::{Deserialize, Serialize};

use abe_core::Version;

/// Runtime 兼容性声明。
///
/// Runtime 必须声明自己实际强制执行的 Contract Feature；**未实现的约束不得伪装为已执行**
/// （ABE-ENG-001 §7.2）。本结构因此显式区分“支持”与“实际强制”。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeCompatibility {
    /// 目标 Runtime 标识。
    pub runtime_id: String,
    /// 支持的契约版本区间下界（含）。
    pub min_contract_version: Version,
    /// 支持的契约版本区间上界（含）。
    pub max_contract_version: Version,
    /// Runtime 实际强制执行的契约特性。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enforced_features: Vec<String>,
    /// Runtime 声明**不**强制执行的契约特性。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared_unenforced_features: Vec<String>,
}

impl RuntimeCompatibility {
    /// 该 Runtime 是否强制执行指定特性。
    pub fn enforces(&self, feature: &str) -> bool {
        self.enforced_features.iter().any(|f| f == feature)
    }

    /// 契约版本是否落在支持区间内。
    pub fn accepts_version(&self, contract_version: &Version) -> bool {
        contract_version >= &self.min_contract_version
            && contract_version <= &self.max_contract_version
    }
}

/// 兼容性检查结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatibilityReport {
    /// 是否兼容。
    pub compatible: bool,
    /// 阻塞性问题。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocking_issues: Vec<String>,
    /// 提示性问题。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl CompatibilityReport {
    /// 构造兼容报告。
    pub fn compatible() -> Self {
        Self {
            compatible: true,
            blocking_issues: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// 构造不兼容报告。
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

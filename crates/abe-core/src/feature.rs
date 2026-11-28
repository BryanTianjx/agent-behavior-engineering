//! 特性集合 `FeatureSet`。

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

/// 一组特性名。
///
/// 用于 Backend / Verifier 声明其支持的 IR 特性子集（ABE-ENG-001 §8.2）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FeatureSet(BTreeSet<String>);

impl FeatureSet {
    /// 空集合。
    pub fn new() -> Self {
        Self(BTreeSet::new())
    }

    /// 由迭代器构造。
    pub fn from_iter_str<I, S>(items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self(items.into_iter().map(Into::into).collect())
    }

    /// 插入一个特性。
    pub fn insert(&mut self, feature: impl Into<String>) -> &mut Self {
        self.0.insert(feature.into());
        self
    }

    /// 是否包含指定特性。
    pub fn contains(&self, feature: &str) -> bool {
        self.0.contains(feature)
    }

    /// 特性数量。
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 迭代全部特性（按字典序，结果确定）。
    pub fn iter(&self) -> impl Iterator<Item = &String> {
        self.0.iter()
    }

    /// 本集合是否覆盖 `other` 的全部特性（`other ⊆ self`）。
    pub fn covers(&self, other: &Self) -> bool {
        other.0.iter().all(|f| self.0.contains(f))
    }

    /// 本集合缺少的特性（`other - self`），用于生成 ABE-MAP 诊断。
    pub fn missing_from<'a>(&self, other: &'a Self) -> Vec<&'a str> {
        other
            .0
            .iter()
            .filter(|f| !self.0.contains(*f))
            .map(String::as_str)
            .collect()
    }
}

impl fmt::Display for FeatureSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let joined: Vec<&str> = self.0.iter().map(String::as_str).collect();
        f.write_str(&joined.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_reports_missing_features() {
        let supported = FeatureSet::from_iter_str(["states", "transitions"]);
        let needed = FeatureSet::from_iter_str(["states", "timing"]);
        assert!(!supported.covers(&needed));
        assert_eq!(supported.missing_from(&needed), vec!["timing"]);
    }

    #[test]
    fn iteration_is_deterministic() {
        let set = FeatureSet::from_iter_str(["b", "a"]);
        let rendered: Vec<&str> = set.iter().map(String::as_str).collect();
        assert_eq!(rendered, vec!["a", "b"]);
    }
}

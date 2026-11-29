//! Feature set `FeatureSet`.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

/// A set of feature names.
///
/// Used by Backend / Verifier to declare the subset of IR features they support (ABE-ENG-001 §8.2).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FeatureSet(BTreeSet<String>);

impl FeatureSet {
    /// Empty set.
    pub fn new() -> Self {
        Self(BTreeSet::new())
    }

    /// Construct from an iterator.
    pub fn from_iter_str<I, S>(items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self(items.into_iter().map(Into::into).collect())
    }

    /// Insert a feature.
    pub fn insert(&mut self, feature: impl Into<String>) -> &mut Self {
        self.0.insert(feature.into());
        self
    }

    /// Whether a given feature is contained.
    pub fn contains(&self, feature: &str) -> bool {
        self.0.contains(feature)
    }

    /// Number of features.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Iterate over all features (in lexicographic order, deterministic).
    pub fn iter(&self) -> impl Iterator<Item = &String> {
        self.0.iter()
    }

    /// Whether this set covers all features of `other` (`other` is a subset of `self`).
    pub fn covers(&self, other: &Self) -> bool {
        other.0.iter().all(|f| self.0.contains(f))
    }

    /// Features missing from this set (`other - self`), used to generate ABE-MAP diagnostics.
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

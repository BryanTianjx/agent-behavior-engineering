//! Transformation rule sets.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

use crate::manifest::{MappingType, SemanticLoss};

/// A single transformation rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransformationRule {
    /// Rule identifier.
    pub rule_id: StableId,
    /// Rule description.
    pub description: String,
    /// Mapping type.
    pub mapping_type: MappingType,
    /// Rule assumptions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// Semantic loss declared by the rule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub semantic_loss: Vec<SemanticLoss>,
}

/// Transformation rule set.
///
/// The rule set version participates in execution-time pinning (ABE-ENG-001 §15): the same IR + the same rule version
/// must produce reproducible output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransformationRuleSet {
    /// Rule set identifier.
    pub rule_set_id: String,
    /// Rule set version.
    pub rule_set_version: String,
    /// Rules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<TransformationRule>,
}

impl TransformationRuleSet {
    /// Construct a rule set.
    pub fn new(rule_set_id: impl Into<String>, rule_set_version: impl Into<String>) -> Self {
        Self {
            rule_set_id: rule_set_id.into(),
            rule_set_version: rule_set_version.into(),
            rules: Vec::new(),
        }
    }

    /// Append a rule.
    pub fn push(&mut self, rule: TransformationRule) {
        self.rules.push(rule);
    }

    /// Look up a rule.
    pub fn rule(&self, rule_id: &str) -> Option<&TransformationRule> {
        self.rules.iter().find(|r| r.rule_id.as_str() == rule_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(rule_id: &str, mapping_type: MappingType) -> TransformationRule {
        TransformationRule {
            rule_id: StableId::new(rule_id).expect("valid rule id"),
            description: format!("{rule_id} description"),
            mapping_type,
            assumptions: vec!["the runtime enforces the contract".to_string()],
            semantic_loss: Vec::new(),
        }
    }

    #[test]
    fn rule_set_lookup_hits_exactly_one_rule() {
        let mut rule_set = TransformationRuleSet::new("ir-to-contract", "0.1.0");
        rule_set.push(rule("map-state", MappingType::Projection));
        rule_set.push(rule("map-action", MappingType::Refinement));

        let found = rule_set.rule("map-action").expect("rule must be found");
        assert_eq!(found.description, "map-action description");
        assert_eq!(found.mapping_type, MappingType::Refinement);
        assert!(
            rule_set.rule("map-unknown").is_none(),
            "An unknown rule must return None and must not fall back to an arbitrary rule"
        );
        assert!(
            rule_set
                .rule("map-state")
                .is_some_and(|r| r.mapping_type == MappingType::Projection),
            "Lookup must match exactly by rule identifier"
        );
    }

    #[test]
    fn rule_set_keeps_version_and_rule_order() {
        // The rule set version participates in execution-time pinning (ABE-ENG-001 §15): the same IR + the same rule version
        // must produce reproducible output, so both rule order and version must be preserved verbatim.
        let mut rule_set = TransformationRuleSet::new("ir-to-contract", "0.3.0");
        rule_set.push(rule("second", MappingType::Projection));
        rule_set.push(rule("first", MappingType::Lossless));

        assert_eq!(rule_set.rule_set_id, "ir-to-contract");
        assert_eq!(rule_set.rule_set_version, "0.3.0");
        assert_eq!(
            rule_set
                .rules
                .iter()
                .map(|r| r.rule_id.as_str())
                .collect::<Vec<_>>(),
            vec!["second", "first"],
            "Rule order must be preserved as inserted (no sorting or deduplication)"
        );

        // Still restored verbatim after serialization (the rule set version is part of artifact provenance).
        let json = serde_json::to_string(&rule_set).expect("serialize rule set");
        let parsed: TransformationRuleSet = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, rule_set);
    }
}

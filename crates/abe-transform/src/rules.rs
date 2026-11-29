//! 转换规则集。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

use crate::manifest::{MappingType, SemanticLoss};

/// 单条转换规则。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransformationRule {
    /// 规则标识。
    pub rule_id: StableId,
    /// 规则描述。
    pub description: String,
    /// 映射类型。
    pub mapping_type: MappingType,
    /// 规则假设。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// 规则声明的语义损失。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub semantic_loss: Vec<SemanticLoss>,
}

/// 转换规则集。
///
/// 规则集版本参与执行期固定（ABE-ENG-001 §15）：同一 IR + 同一规则版本
/// 必须产生可重复的输出。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransformationRuleSet {
    /// 规则集标识。
    pub rule_set_id: String,
    /// 规则集版本。
    pub rule_set_version: String,
    /// 规则。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<TransformationRule>,
}

impl TransformationRuleSet {
    /// 构造规则集。
    pub fn new(rule_set_id: impl Into<String>, rule_set_version: impl Into<String>) -> Self {
        Self {
            rule_set_id: rule_set_id.into(),
            rule_set_version: rule_set_version.into(),
            rules: Vec::new(),
        }
    }

    /// 追加规则。
    pub fn push(&mut self, rule: TransformationRule) {
        self.rules.push(rule);
    }

    /// 查找规则。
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
            "未知规则必须返回 None，不得回落到任意一条规则"
        );
        assert!(
            rule_set
                .rule("map-state")
                .is_some_and(|r| r.mapping_type == MappingType::Projection),
            "查找必须按规则标识精确命中"
        );
    }

    #[test]
    fn rule_set_keeps_version_and_rule_order() {
        // 规则集版本参与执行期固定（ABE-ENG-001 §15）：同一 IR + 同一规则版本
        // 必须产生可重复输出，因此规则顺序与版本都必须原样保存。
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
            "规则顺序必须按插入顺序保持（不得排序或去重）"
        );

        // 序列化后仍能原样恢复（规则集版本是产物溯源的一部分）。
        let json = serde_json::to_string(&rule_set).expect("serialize rule set");
        let parsed: TransformationRuleSet = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, rule_set);
    }
}

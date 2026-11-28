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

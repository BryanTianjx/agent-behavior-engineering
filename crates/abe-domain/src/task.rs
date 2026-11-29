//! 任务与行为动作。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// 风险等级。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskClass {
    /// 只读、无副作用。
    Low,
    /// 有可逆副作用。
    Medium,
    /// 不可逆或高影响副作用。
    High,
}

impl RiskClass {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            RiskClass::Low => "low",
            RiskClass::Medium => "medium",
            RiskClass::High => "high",
        }
    }
}

/// 重试分类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetryClass {
    /// 可安全重试。
    Safe,
    /// 需要幂等键后才可重试。
    IdempotentOnly,
    /// 结果未知，禁止自动重试（须对账）。
    UnknownOutcome,
    /// 不可重试。
    Never,
}

impl RetryClass {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            RetryClass::Safe => "safe",
            RetryClass::IdempotentOnly => "idempotent_only",
            RetryClass::UnknownOutcome => "unknown_outcome",
            RetryClass::Never => "never",
        }
    }
}

/// 超时策略。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeoutPolicy {
    /// 超时时长（毫秒）。
    pub timeout_ms: u64,
    /// 超时后的动作描述。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_timeout: Option<String>,
}

/// 行为动作：可执行的行为单元。
///
/// 字段对应 ABE-ARCH-001 §5.2 `BehaviorAction`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorAction {
    /// 动作标识。
    pub action_id: StableId,
    /// 执行者。
    pub actor_ref: StableId,
    /// 动作名称。
    pub name: String,
    /// 前置条件（受控表达式文本）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preconditions: Vec<String>,
    /// 效果描述。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    /// 所需 capability。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<String>,
    /// 风险等级。
    pub risk_class: RiskClass,
    /// 超时策略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_policy: Option<TimeoutPolicy>,
    /// 重试分类。
    pub retry_class: RetryClass,
    /// 证据要求标识。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_requirements: Vec<StableId>,
    /// 关联的需求引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

impl BehaviorAction {
    /// 构造行为动作。
    pub fn new(
        action_id: StableId,
        actor_ref: StableId,
        name: impl Into<String>,
        risk_class: RiskClass,
    ) -> Self {
        Self {
            action_id,
            actor_ref,
            name: name.into(),
            preconditions: Vec::new(),
            effects: Vec::new(),
            capability_requirements: Vec::new(),
            risk_class,
            timeout_policy: None,
            retry_class: RetryClass::Never,
            evidence_requirements: Vec::new(),
            requirement_refs: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risk_class_orders_from_low_to_high() {
        // 风险等级带全序：上层按 `>=` 决定是否要求人工审批，顺序写反会静默降低要求。
        assert!(RiskClass::Low < RiskClass::Medium);
        assert!(RiskClass::Medium < RiskClass::High);
        assert!(RiskClass::Low < RiskClass::High);

        let mut shuffled = vec![RiskClass::High, RiskClass::Low, RiskClass::Medium];
        shuffled.sort();
        assert_eq!(
            shuffled,
            vec![RiskClass::Low, RiskClass::Medium, RiskClass::High]
        );
        assert_eq!(shuffled.iter().max(), Some(&RiskClass::High));
    }

    #[test]
    fn risk_class_names_match_serialized_names() {
        // `as_str()` 的取值会写进 Runtime Contract（`risk_class`），必须与 IR JSON 的
        // serde 名称一致，否则同一动作在两处有不同名字。
        let expected = [
            (RiskClass::Low, "low"),
            (RiskClass::Medium, "medium"),
            (RiskClass::High, "high"),
        ];
        for (risk, name) in expected {
            assert_eq!(risk.as_str(), name);
            assert_eq!(
                serde_json::to_string(&risk).expect("serialize risk class"),
                format!("\"{name}\"")
            );
        }
    }

    #[test]
    fn retry_class_names_match_serialized_names() {
        let expected = [
            (RetryClass::Safe, "safe"),
            (RetryClass::IdempotentOnly, "idempotent_only"),
            (RetryClass::UnknownOutcome, "unknown_outcome"),
            (RetryClass::Never, "never"),
        ];
        for (retry, name) in expected {
            assert_eq!(retry.as_str(), name);
            assert_eq!(
                serde_json::to_string(&retry).expect("serialize retry class"),
                format!("\"{name}\"")
            );
            let parsed: RetryClass =
                serde_json::from_str(&format!("\"{name}\"")).expect("deserialize retry class");
            assert_eq!(parsed, retry);
        }
    }

    #[test]
    fn behavior_action_defaults_are_fail_closed() {
        let action = BehaviorAction::new(
            StableId::new("read").expect("valid id"),
            StableId::new("agent").expect("valid id"),
            "Read tool",
            RiskClass::Low,
        );

        assert_eq!(
            action.retry_class,
            RetryClass::Never,
            "新建动作默认不得自动重试（未知结果必须对账）"
        );
        assert!(action.capability_requirements.is_empty());
        assert!(action.timeout_policy.is_none());
        assert!(action.preconditions.is_empty());
        assert!(action.effects.is_empty());
        assert!(action.evidence_requirements.is_empty());
        assert_eq!(action.name, "Read tool");
    }

    #[test]
    fn timeout_policy_omits_unset_aftermath() {
        // `on_timeout` 缺省时不得出现在 IR JSON 里（否则缺省语义会被写成显式空值）。
        let policy = TimeoutPolicy {
            timeout_ms: 1500,
            on_timeout: None,
        };
        let json = serde_json::to_string(&policy).expect("serialize timeout policy");
        assert_eq!(json, "{\"timeout_ms\":1500}");

        let parsed: TimeoutPolicy = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, policy);
    }
}

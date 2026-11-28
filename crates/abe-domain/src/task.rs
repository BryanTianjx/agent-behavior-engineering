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

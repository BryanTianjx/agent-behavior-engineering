//! Tasks and behavior actions.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Risk level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskClass {
    /// Read-only, no side effects.
    Low,
    /// Has reversible side effects.
    Medium,
    /// Irreversible or high-impact side effects.
    High,
}

impl RiskClass {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            RiskClass::Low => "low",
            RiskClass::Medium => "medium",
            RiskClass::High => "high",
        }
    }
}

/// Retry classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetryClass {
    /// Safe to retry.
    Safe,
    /// Retryable only with an idempotency key.
    IdempotentOnly,
    /// Outcome unknown; automatic retries are forbidden (reconciliation is required).
    UnknownOutcome,
    /// Not retryable.
    Never,
}

impl RetryClass {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            RetryClass::Safe => "safe",
            RetryClass::IdempotentOnly => "idempotent_only",
            RetryClass::UnknownOutcome => "unknown_outcome",
            RetryClass::Never => "never",
        }
    }
}

/// Timeout policy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeoutPolicy {
    /// Timeout duration (milliseconds).
    pub timeout_ms: u64,
    /// Action description after a timeout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_timeout: Option<String>,
}

/// Behavior action: an executable unit of behavior.
///
/// Fields correspond to ABE-ARCH-001 §5.2 `BehaviorAction`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorAction {
    /// Action identifier.
    pub action_id: StableId,
    /// Executor.
    pub actor_ref: StableId,
    /// Action name.
    pub name: String,
    /// Precondition (controlled expression text).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preconditions: Vec<String>,
    /// Effect description.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    /// Required capability.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<String>,
    /// Risk level.
    pub risk_class: RiskClass,
    /// Timeout policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_policy: Option<TimeoutPolicy>,
    /// Retry classification.
    pub retry_class: RetryClass,
    /// Evidence requirement identifier.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_requirements: Vec<StableId>,
    /// Associated requirement reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<StableId>,
}

impl BehaviorAction {
    /// Construct a behavior action.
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
        // Risk classes are totally ordered: higher layers use `>=` to decide whether human approval is required; reversing the order would silently lower the requirement.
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
        // The values returned by `as_str()` are written into the Runtime Contract (`risk_class`) and must match the serde
        // names in IR JSON, otherwise the same action would have different names in the two places.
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
            "A newly created action must not auto-retry by default (an unknown outcome requires reconciliation)"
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
        // When `on_timeout` is absent it must not appear in IR JSON (otherwise the default semantics would be written as an explicit empty value).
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

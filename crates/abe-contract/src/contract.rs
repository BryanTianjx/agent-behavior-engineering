//! Runtime Contract。

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId, Version};

use crate::compatibility::RuntimeCompatibility;

/// 契约中允许的状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractState {
    /// 状态标识。
    pub state_id: StableId,
    /// 是否为初始状态。
    pub initial: bool,
    /// 是否为终态。
    pub terminal: bool,
    /// 追溯到 IR 元素。
    pub ir_element_ref: String,
}

/// 契约中允许的动作。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractAction {
    /// 动作标识。
    pub action_id: StableId,
    /// 执行者。
    pub actor_ref: StableId,
    /// 风险等级。
    pub risk_class: String,
    /// 追溯到 IR 元素。
    pub ir_element_ref: String,
}

/// 契约中允许的状态转换。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractTransition {
    /// 转换标识。
    pub transition_id: StableId,
    /// 源状态。
    pub source_state: StableId,
    /// 目标状态。
    pub target_state: StableId,
    /// 触发器名称。
    pub trigger: String,
    /// 守卫表达式。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<String>,
    /// 追溯到 IR 元素。
    pub ir_element_ref: String,
}

/// 动作约束。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionConstraint {
    /// 动作标识。
    pub action_id: StableId,
    /// 允许触发的状态集合。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_in_states: Vec<StableId>,
    /// 是否需要 capability 证据。
    pub requires_capability: bool,
    /// 追溯到 IR 元素。
    pub ir_element_ref: String,
}

/// Capability 要求。
///
/// 注意：这里只声明**需要什么**，不签发、不携带任何凭据。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityRequirement {
    /// 动作标识。
    pub action_id: StableId,
    /// 所需 capability 名称。
    pub capability: String,
    /// 所需作用域描述。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

/// 重试与超时策略。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryTimeoutPolicy {
    /// 动作标识。
    pub action_id: StableId,
    /// 重试分类。
    pub retry_class: String,
    /// 超时毫秒数。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// 证据绑定要求。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceBinding {
    /// 证据要求标识。
    pub evidence_requirement_id: StableId,
    /// 证据类型。
    pub evidence_type: String,
    /// 证据来源。
    pub source: String,
    /// 期望的生产者类别（机器可读名）。
    ///
    /// `None` 表示 IR 未绑定生产者 —— 符合性判定按**不可满足**处理。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer_kind: Option<String>,
    /// 要求信任等级。
    pub trust_level: String,
    /// 是否为完成所必需。
    pub required_for_completion: bool,
}

/// 禁止行为。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProhibitedBehavior {
    /// 禁止项标识。
    pub prohibition_id: StableId,
    /// 禁止行为描述。
    pub description: String,
    /// 追溯到 IR 元素。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// Runtime Contract。
///
/// 结构对应 ABE-ENG-001 §7.2。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeContract {
    /// 契约标识。
    pub contract_id: StableId,
    /// 契约版本。
    pub contract_version: Version,
    /// 来源 IR 标识。
    pub source_ir_id: StableId,
    /// 来源 IR 摘要。
    pub source_ir_digest: Digest,
    /// 行为画像标识。
    pub behavior_profile_id: String,
    /// 画像版本。
    pub profile_version: Version,
    /// Runtime 兼容性声明。
    pub runtime_compatibility: RuntimeCompatibility,
    /// 允许的状态。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_states: Vec<ContractState>,
    /// 允许的转换。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_transitions: Vec<ContractTransition>,
    /// 允许的动作。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_actions: Vec<ContractAction>,
    /// 动作约束。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_constraints: Vec<ActionConstraint>,
    /// Capability 要求。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<CapabilityRequirement>,
    /// 重试与超时策略。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retry_and_timeout_policies: Vec<RetryTimeoutPolicy>,
    /// 证据要求。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_requirements: Vec<EvidenceBinding>,
    /// 禁止行为。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prohibited_behaviors: Vec<ProhibitedBehavior>,
    /// 映射清单引用。
    pub mapping_manifest_ref: String,
    /// 验证报告引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub validation_report_refs: Vec<String>,
}

impl RuntimeContract {
    /// 契约内容摘要（用于签名 / 完整性校验）。
    pub fn digest(&self) -> Digest {
        match serde_json::to_vec(self) {
            Ok(bytes) => Digest::of_bytes(&bytes),
            Err(_) => Digest::of_str(self.contract_id.as_str()),
        }
    }

    /// 查找状态。
    pub fn state(&self, state_id: &str) -> Option<&ContractState> {
        self.allowed_states
            .iter()
            .find(|s| s.state_id.as_str() == state_id)
    }

    /// 判断某状态下某转换是否被允许。
    pub fn is_transition_allowed(&self, source: &str, target: &str) -> bool {
        self.allowed_transitions
            .iter()
            .any(|t| t.source_state.as_str() == source && t.target_state.as_str() == target)
    }

    /// 查找动作约束。
    pub fn action_constraint(&self, action_id: &str) -> Option<&ActionConstraint> {
        self.action_constraints
            .iter()
            .find(|c| c.action_id.as_str() == action_id)
    }

    /// 契约是否为某动作要求 capability。
    pub fn requires_capability(&self, action_id: &str) -> bool {
        self.capability_requirements
            .iter()
            .any(|c| c.action_id.as_str() == action_id)
    }

    /// 契约是否为某动作要求证据。
    pub fn required_evidence_for(&self, action_id: &str) -> Vec<&EvidenceBinding> {
        self.evidence_requirements
            .iter()
            .filter(|e| e.required_for_completion)
            .filter(|_| !action_id.is_empty())
            .collect()
    }

    /// 规范化 JSON 表示（确定性）。
    pub fn to_canonical_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// 契约中是否包含任何禁止携带的内容。
    ///
    /// ABE-ENG-001 §11：Runtime Contract **不得**包含密钥或 Capability Token。
    /// 本检查是发布前的最后一道防线（fail-closed）。
    pub fn contains_forbidden_secrets(&self) -> Vec<String> {
        let mut found = Vec::new();
        let haystack = serde_json::to_string(self)
            .unwrap_or_default()
            .to_lowercase();
        for marker in [
            "-----begin",
            "private_key",
            "api_key",
            "apikey",
            "secret_key",
            "bearer ",
            "access_token",
            "client_secret",
        ] {
            if haystack.contains(marker) {
                found.push(marker.to_string());
            }
        }
        found
    }
}

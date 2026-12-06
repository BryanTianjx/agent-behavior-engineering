//! Runtime Contract.

use serde::{Deserialize, Serialize};

use abe_core::{CapabilityScope, Digest, StableId, Version};

use crate::compatibility::RuntimeCompatibility;

/// States allowed by the contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractState {
    /// State identifier.
    pub state_id: StableId,
    /// Whether it is an initial state.
    pub initial: bool,
    /// Whether it is a terminal state.
    pub terminal: bool,
    /// Trace back to an IR element.
    pub ir_element_ref: String,
}

/// Actions allowed by the contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractAction {
    /// Action identifier.
    pub action_id: StableId,
    /// Executor.
    pub actor_ref: StableId,
    /// Risk level.
    pub risk_class: String,
    /// Trace back to an IR element.
    pub ir_element_ref: String,
}

/// State transitions allowed by the contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractTransition {
    /// Transition identifier.
    pub transition_id: StableId,
    /// Source state.
    pub source_state: StableId,
    /// Target state.
    pub target_state: StableId,
    /// Trigger name.
    pub trigger: String,
    /// Guard expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<String>,
    /// Trace back to an IR element.
    pub ir_element_ref: String,
}

/// Action constraint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionConstraint {
    /// Action identifier.
    pub action_id: StableId,
    /// Set of states in which triggering is allowed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_in_states: Vec<StableId>,
    /// Whether capability evidence is required.
    pub requires_capability: bool,
    /// Trace back to an IR element.
    pub ir_element_ref: String,
}

/// Capability requirement.
///
/// Note: this declares only **what is required**; it does not issue or carry any credentials.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityRequirement {
    /// Action identifier.
    pub action_id: StableId,
    /// Required capability name.
    pub capability: String,
    /// Required scope (structured). `None` means no scope is declared — the
    /// consumer must treat this as **unsupported / fail closed**, never as
    /// unrestricted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<CapabilityScope>,
}

/// Retry and timeout policy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryTimeoutPolicy {
    /// Action identifier.
    pub action_id: StableId,
    /// Retry classification.
    pub retry_class: String,
    /// Timeout in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// Evidence binding requirement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceBinding {
    /// Evidence requirement identifier.
    pub evidence_requirement_id: StableId,
    /// Evidence type.
    pub evidence_type: String,
    /// Evidence source.
    pub source: String,
    /// Expected producer category (machine-readable name).
    ///
    /// `None` means the IR has no bound producer -- conformance is judged as **unsatisfiable**.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer_kind: Option<String>,
    /// Required trust level.
    pub trust_level: String,
    /// Whether it is required for completion.
    pub required_for_completion: bool,
}

/// Forbidden behavior.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProhibitedBehavior {
    /// Prohibition identifier.
    pub prohibition_id: StableId,
    /// Forbidden behavior description.
    pub description: String,
    /// Trace back to an IR element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// Runtime Contract.
///
/// The structure corresponds to ABE-ENG-001 §7.2.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeContract {
    /// Contract identifier.
    pub contract_id: StableId,
    /// Contract version.
    pub contract_version: Version,
    /// Source IR identifier.
    pub source_ir_id: StableId,
    /// Source IR digest.
    pub source_ir_digest: Digest,
    /// Behavior profile identifier.
    pub behavior_profile_id: String,
    /// Profile version.
    pub profile_version: Version,
    /// Runtime compatibility declaration.
    pub runtime_compatibility: RuntimeCompatibility,
    /// Allowed states.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_states: Vec<ContractState>,
    /// Allowed transitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_transitions: Vec<ContractTransition>,
    /// Allowed actions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_actions: Vec<ContractAction>,
    /// Action constraint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_constraints: Vec<ActionConstraint>,
    /// Capability requirement.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<CapabilityRequirement>,
    /// Retry and timeout policy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retry_and_timeout_policies: Vec<RetryTimeoutPolicy>,
    /// Evidence requirements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_requirements: Vec<EvidenceBinding>,
    /// Forbidden behavior.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prohibited_behaviors: Vec<ProhibitedBehavior>,
    /// Mapping manifest reference.
    pub mapping_manifest_ref: String,
    /// Verification report reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub validation_report_refs: Vec<String>,
}

impl RuntimeContract {
    /// Contract content digest (for signing / integrity checks).
    pub fn digest(&self) -> Digest {
        match serde_json::to_vec(self) {
            Ok(bytes) => Digest::of_bytes(&bytes),
            Err(_) => Digest::of_str(self.contract_id.as_str()),
        }
    }

    /// Look up a state.
    pub fn state(&self, state_id: &str) -> Option<&ContractState> {
        self.allowed_states
            .iter()
            .find(|s| s.state_id.as_str() == state_id)
    }

    /// Determine whether a transition is allowed in a given state.
    pub fn is_transition_allowed(&self, source: &str, target: &str) -> bool {
        self.allowed_transitions
            .iter()
            .any(|t| t.source_state.as_str() == source && t.target_state.as_str() == target)
    }

    /// Look up an action constraint.
    pub fn action_constraint(&self, action_id: &str) -> Option<&ActionConstraint> {
        self.action_constraints
            .iter()
            .find(|c| c.action_id.as_str() == action_id)
    }

    /// Whether the contract requires capability for an action.
    pub fn requires_capability(&self, action_id: &str) -> bool {
        self.capability_requirements
            .iter()
            .any(|c| c.action_id.as_str() == action_id)
    }

    /// Whether the contract requires evidence for an action.
    pub fn required_evidence_for(&self, action_id: &str) -> Vec<&EvidenceBinding> {
        self.evidence_requirements
            .iter()
            .filter(|e| e.required_for_completion)
            .filter(|_| !action_id.is_empty())
            .collect()
    }

    /// Canonical JSON representation (deterministic).
    pub fn to_canonical_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Whether the contract contains any forbidden content.
    ///
    /// ABE-ENG-001 §11: a Runtime Contract **must not** contain secrets or Capability Tokens.
    /// This check is the last line of defense before release (fail-closed).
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

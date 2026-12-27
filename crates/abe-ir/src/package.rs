//! Canonical IR Package.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use abe_core::{Digest, StableId, Version};
use abe_diagnostics::Diagnostic;
use abe_domain::{
    AcceptanceCriterion, Actor, AgentDefinition, BehaviorAction, BehaviorState, Goal, Message,
    Resource,
};

use crate::reference::{ElementRef, ElementRefKind, TraceLink};
use crate::transition::BehaviorTransition;

/// Requirement item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requirement {
    /// Requirement identifier.
    pub requirement_id: StableId,
    /// Requirement description.
    pub description: String,
    /// Risk level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_class: Option<String>,
    /// Acceptance condition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance_criteria: Vec<AcceptanceCriterion>,
}

/// Task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    /// Job identifier.
    pub task_id: StableId,
    /// Task description.
    pub description: String,
    /// Owning goal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal_ref: Option<StableId>,
    /// Subtasks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtask_refs: Vec<StableId>,
}

/// Interaction scenario.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionScenario {
    /// Scenario identifier.
    pub interaction_id: StableId,
    /// Scenario name.
    pub name: String,
    /// Message sequence composing the scenario.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub message_refs: Vec<StableId>,
    /// Associated state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_ref: Option<StableId>,
}

/// Workflow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    /// Workflow identifier.
    pub workflow_id: StableId,
    /// Workflow name.
    pub name: String,
    /// Contained actions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<StableId>,
    /// Contained transitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transition_refs: Vec<StableId>,
}

/// Behavior constraint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorConstraint {
    /// Constraint identifier.
    pub constraint_id: StableId,
    /// Constraint description.
    pub description: String,
    /// Constraint type, e.g. `invariant` / `policy`.
    pub constraint_type: String,
    /// Constraint expression (controlled subset text).
    pub expression: String,
    /// Associated evidence requirement.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_requirement_refs: Vec<StableId>,
}

/// Evidence requirements.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceRequirement {
    /// Evidence requirement identifier.
    pub evidence_requirement_id: StableId,
    /// Evidence type.
    pub evidence_type: String,
    /// Evidence source.
    pub source: String,
    /// Expected producer category (machine-readable name, consistent with `abe_evidence::ProducerKind`).
    ///
    /// Conformance judging uses this to close the loophole where a different producer impersonates the expected one: when absent, the requirement
    /// is **unsatisfiable** (there is no way to tell whether the evidence came from the expected producer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer_kind: Option<String>,
    /// Association key.
    pub correlation_key: String,
    /// Integrity requirement.
    pub integrity_requirement: String,
    /// Required trust level.
    pub trust_level: String,
    /// Whether it is required for completion.
    pub required_for_completion: bool,
}

/// Canonical IR Package.
///
/// The structure corresponds to ABE-ENG-001 §7.1. Core semantic fields are strongly typed; `extensions` is only for
/// namespace-isolated non-core extensions and **must not** be used to bypass required fields or validation rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanonicalIrPackage {
    /// Package identifier.
    pub package_id: StableId,
    /// IR Schema version.
    pub schema_version: Version,
    /// Behavioral semantic version.
    pub behavior_version: Version,
    /// Owning project identifier.
    pub project_id: StableId,
    /// Agent definition.
    pub agent_definition: AgentDefinition,
    /// Requirements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirements: Vec<Requirement>,
    /// Actors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actors: Vec<Actor>,
    /// Goal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<Goal>,
    /// Task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<Task>,
    /// Behavior actions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<BehaviorAction>,
    /// Behavior state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<BehaviorState>,
    /// State transitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<BehaviorTransition>,
    /// Interaction scenario.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interactions: Vec<InteractionScenario>,
    /// Workflow.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workflows: Vec<Workflow>,
    /// Constraints.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<BehaviorConstraint>,
    /// Evidence requirements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_requirements: Vec<EvidenceRequirement>,
    /// Resources.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<Resource>,
    /// Message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<Message>,
    /// Traceability links.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trace_links: Vec<TraceLink>,
    /// Namespace-isolated non-core extensions.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, Value>,
}

impl CanonicalIrPackage {
    /// Compute the IR content digest (used for Contract provenance and execution-time pinning).
    pub fn digest(&self) -> Digest {
        match serde_json::to_vec(self) {
            Ok(bytes) => Digest::of_bytes(&bytes),
            Err(_) => Digest::of_str(&format!("{}:{}", self.package_id, self.behavior_version)),
        }
    }

    /// Look up a state.
    pub fn state(&self, state_id: &str) -> Option<&BehaviorState> {
        self.states.iter().find(|s| s.state_id.as_str() == state_id)
    }

    /// Look up an action.
    pub fn action(&self, action_id: &str) -> Option<&BehaviorAction> {
        self.actions
            .iter()
            .find(|a| a.action_id.as_str() == action_id)
    }

    /// Look up an actor.
    pub fn actor(&self, actor_id: &str) -> Option<&Actor> {
        self.actors.iter().find(|a| a.actor_id.as_str() == actor_id)
    }

    /// Look up an evidence requirement.
    pub fn evidence_requirement(&self, id: &str) -> Option<&EvidenceRequirement> {
        self.evidence_requirements
            .iter()
            .find(|e| e.evidence_requirement_id.as_str() == id)
    }

    /// Determine whether an element reference points to an element in this package (exact `kind:id` match).
    ///
    /// This is the entry point for the criterion "a graphical node can be located to a Canonical IR element": the IR is the criterion, the view is the defendant.
    /// An unknown prefix (`ElementRef::kind()` is `None`) always returns `false`; no lenient matching is performed.
    pub fn contains_element(&self, element: &ElementRef) -> bool {
        let Some(kind) = element.kind() else {
            return false;
        };
        let id = element.id();
        match kind {
            ElementRefKind::Agent => self.agent_definition.agent_id.as_str() == id,
            ElementRefKind::Requirement => self
                .requirements
                .iter()
                .any(|e| e.requirement_id.as_str() == id),
            ElementRefKind::Actor => self.actors.iter().any(|e| e.actor_id.as_str() == id),
            ElementRefKind::Goal => self.goals.iter().any(|e| e.goal_id.as_str() == id),
            ElementRefKind::Task => self.tasks.iter().any(|e| e.task_id.as_str() == id),
            ElementRefKind::Action => self.actions.iter().any(|e| e.action_id.as_str() == id),
            ElementRefKind::State => self.states.iter().any(|e| e.state_id.as_str() == id),
            ElementRefKind::Transition => self
                .transitions
                .iter()
                .any(|e| e.transition_id.as_str() == id),
            ElementRefKind::Interaction => self
                .interactions
                .iter()
                .any(|e| e.interaction_id.as_str() == id),
            ElementRefKind::Workflow => self.workflows.iter().any(|e| e.workflow_id.as_str() == id),
            ElementRefKind::Constraint => self
                .constraints
                .iter()
                .any(|e| e.constraint_id.as_str() == id),
            ElementRefKind::EvidenceRequirement => self
                .evidence_requirements
                .iter()
                .any(|e| e.evidence_requirement_id.as_str() == id),
            ElementRefKind::Message => self.messages.iter().any(|e| e.message_id.as_str() == id),
            ElementRefKind::Resource => self.resources.iter().any(|e| e.resource_id.as_str() == id),
        }
    }

    /// All IR element references (for reference-integrity validation).
    pub fn known_element_ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        ids.push(self.agent_definition.agent_id.as_str().to_string());
        for r in &self.requirements {
            ids.push(r.requirement_id.as_str().to_string());
        }
        for a in &self.actors {
            ids.push(a.actor_id.as_str().to_string());
        }
        for g in &self.goals {
            ids.push(g.goal_id.as_str().to_string());
        }
        for t in &self.tasks {
            ids.push(t.task_id.as_str().to_string());
        }
        for a in &self.actions {
            ids.push(a.action_id.as_str().to_string());
        }
        for s in &self.states {
            ids.push(s.state_id.as_str().to_string());
        }
        for t in &self.transitions {
            ids.push(t.transition_id.as_str().to_string());
        }
        for i in &self.interactions {
            ids.push(i.interaction_id.as_str().to_string());
        }
        for w in &self.workflows {
            ids.push(w.workflow_id.as_str().to_string());
        }
        for c in &self.constraints {
            ids.push(c.constraint_id.as_str().to_string());
        }
        for e in &self.evidence_requirements {
            ids.push(e.evidence_requirement_id.as_str().to_string());
        }
        for r in &self.resources {
            ids.push(r.resource_id.as_str().to_string());
        }
        for m in &self.messages {
            ids.push(m.message_id.as_str().to_string());
        }
        ids
    }

    /// Serialize canonical content (deterministic: fixed field order, extensions sorted by key).
    pub fn to_canonical_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Parse from JSON.
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }
}

/// Canonicalization result.
pub type NormalizationReport = Vec<Diagnostic>;

#[cfg(test)]
mod tests {
    use super::*;
    use abe_domain::{AgentKind, StateKind};

    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn sample_package() -> CanonicalIrPackage {
        CanonicalIrPackage {
            package_id: StableId::new("pkg:tool-agent").unwrap(),
            schema_version: Version::new(0, 1, 0),
            behavior_version: Version::new(0, 1, 0),
            project_id: StableId::new("project:tool-agent").unwrap(),
            agent_definition: AgentDefinition::new(
                StableId::new("agent:tool-agent").unwrap(),
                "Tool Agent",
                AgentKind::SimpleTool,
                "0.1.0",
            ),
            requirements: Vec::new(),
            actors: Vec::new(),
            goals: Vec::new(),
            tasks: Vec::new(),
            actions: Vec::new(),
            states: vec![BehaviorState {
                state_id: StableId::new("WAITING_TOOL").unwrap(),
                name: "WAITING_TOOL".to_string(),
                kind: StateKind::Waiting,
                requirement_refs: Vec::new(),
            }],
            transitions: Vec::new(),
            interactions: Vec::new(),
            workflows: Vec::new(),
            constraints: Vec::new(),
            evidence_requirements: Vec::new(),
            resources: Vec::new(),
            messages: Vec::new(),
            trace_links: Vec::new(),
            extensions: BTreeMap::new(),
        }
    }

    #[test]
    fn digest_is_deterministic() {
        let p = sample_package();
        assert_eq!(p.digest(), p.digest());
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn round_trips_through_json() {
        let p = sample_package();
        let json = p.to_canonical_json().expect("serialize");
        let back = CanonicalIrPackage::from_json(&json).expect("deserialize");
        assert_eq!(p, back);
    }

    #[test]
    fn known_element_ids_include_states() {
        let p = sample_package();
        assert!(p.known_element_ids().iter().any(|id| id == "WAITING_TOOL"));
    }

    #[test]
    fn contains_element_matches_kind_and_id() {
        let p = sample_package();
        assert!(p.contains_element(&ElementRef::parse("state:WAITING_TOOL")));
        assert!(p.contains_element(&ElementRef::parse("agent:agent:tool-agent")));
        // Valid prefix but identifier does not exist
        assert!(!p.contains_element(&ElementRef::parse("state:NOPE")));
        // Unknown prefix: no lenient matching
        assert!(!p.contains_element(&ElementRef::parse("mystery:WAITING_TOOL")));
        // Kind mismatch: a state ID cannot be used as an action reference
        assert!(!p.contains_element(&ElementRef::parse("action:WAITING_TOOL")));
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn canonical_json_is_deterministic() {
        let p = sample_package();
        let json1 = p.to_canonical_json().expect("serialize");
        let json2 = p.to_canonical_json().expect("serialize");
        assert_eq!(
            json1, json2,
            "canonical JSON must be byte-stable across serializations"
        );
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn digest_changes_on_modification() {
        let p1 = sample_package();
        let d1 = p1.digest();

        // Same package → same digest.
        let p2 = sample_package();
        assert_eq!(
            d1,
            p2.digest(),
            "identical packages must have identical digests"
        );

        // Different package ID → different digest.
        let mut p3 = p1.clone();
        p3.package_id = StableId::new("pkg:modified").unwrap();
        assert_ne!(
            d1,
            p3.digest(),
            "modified package must have a different digest"
        );
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn round_trip_preserves_digest() {
        let p = sample_package();
        let digest_before = p.digest();
        let json = p.to_canonical_json().expect("serialize");
        let back = CanonicalIrPackage::from_json(&json).expect("deserialize");
        assert_eq!(
            digest_before,
            back.digest(),
            "round-trip must preserve digest"
        );
    }

    #[test]
    fn empty_input_deserializes_as_error_not_panic() {
        // The IR deserializer must fail gracefully on empty input, never panic.
        let result = CanonicalIrPackage::from_json("");
        assert!(
            result.is_err(),
            "empty input must be a deserialization error"
        );
    }

    #[test]
    fn malformed_json_deserializes_as_error_not_panic() {
        // Malformed JSON must fail gracefully, never panic.
        let result = CanonicalIrPackage::from_json("{not valid json");
        assert!(
            result.is_err(),
            "malformed JSON must be a deserialization error"
        );
    }
}

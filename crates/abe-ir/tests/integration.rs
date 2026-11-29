//! `abe-ir` integration tests: public API behavior of Canonical IR packages, element references, and state transitions.
//!
//! Covers the three categories of cases required by ABE-ENG-001 §4:
//! - Positive: serialization / deserialization / digest / lookup / references of a valid package;
//! - Negative: invalid JSON and unknown reference prefixes must be rejected (no silent pass);
//! - Boundary: omission of empty collections, trigger names, and boundary values of identifiers and guards.
//!
//! This file uses only the crate's public API (`abe_ir` plus its dependencies `abe_core` / `abe_domain`).

use std::collections::BTreeMap;

use abe_core::{Digest, StableId, Version};
use abe_domain::{
    AcceptanceCriterion, Actor, ActorKind, AgentDefinition, AgentKind, BehaviorAction,
    BehaviorState, Goal, Message, MessageDirection, Resource, ResourceKind, RiskClass, StateKind,
    TransitionGuard,
};
use abe_ir::package::{
    BehaviorConstraint, EvidenceRequirement, InteractionScenario, Requirement, Task, Workflow,
};
use abe_ir::{
    BehaviorTransition, CanonicalIrPackage, ElementRef, ElementRefKind, TraceLink,
    TransitionTrigger,
};

fn id(raw: &str) -> StableId {
    StableId::new(raw).expect("test id must be a valid stable id")
}

fn transition(
    transition_id: &str,
    source: &str,
    target: &str,
    trigger: TransitionTrigger,
) -> BehaviorTransition {
    BehaviorTransition::new(id(transition_id), id(source), id(target), trigger)
}

/// A valid IR package that covers all collection fields.
fn sample_package() -> CanonicalIrPackage {
    let mut first = transition(
        "TR-001",
        "CREATED",
        "WAITING_TOOL",
        TransitionTrigger::Event("validate_request".to_string()),
    );
    first.guard = Some(TransitionGuard::new("request is bounded"));
    first.action_refs = vec![ElementRef::new(
        ElementRefKind::Action,
        &id("validate_request"),
    )];
    first.invariants = vec!["request remains bounded".to_string()];
    first.requirement_refs = vec![id("REQ-001")];

    let mut message_trigger = transition(
        "TR-002",
        "WAITING_TOOL",
        "DONE",
        TransitionTrigger::Message(ElementRef::parse("message:MSG-002")),
    );
    message_trigger.action_refs = vec![ElementRef::new(
        ElementRefKind::Action,
        &id("dispatch_read_tool"),
    )];

    CanonicalIrPackage {
        package_id: id("pkg:tool-agent"),
        schema_version: Version::new(0, 1, 0),
        behavior_version: Version::new(0, 1, 0),
        project_id: id("project:tool-agent"),
        agent_definition: AgentDefinition::new(
            id("agent:tool-agent"),
            "Bounded Tool Agent",
            AgentKind::SimpleTool,
            "0.1.0",
        ),
        requirements: vec![Requirement {
            requirement_id: id("REQ-001"),
            description: "capability evidence is mandatory".to_string(),
            risk_class: Some("medium".to_string()),
            acceptance_criteria: vec![AcceptanceCriterion {
                criterion_id: id("AC-001"),
                description: "dispatch requires capability evidence".to_string(),
                mandatory: true,
                requirement_refs: vec![id("REQ-001")],
            }],
        }],
        actors: vec![
            Actor::new(id("agent"), "Tool Agent", ActorKind::Agent),
            Actor::new(id("tool"), "Read-only Tool", ActorKind::Tool),
        ],
        goals: vec![Goal {
            goal_id: id("GOAL-001"),
            description: "complete one bounded tool call".to_string(),
            acceptance_criteria: vec![AcceptanceCriterion {
                criterion_id: id("AC-G1"),
                description: "all mandatory evidence present".to_string(),
                mandatory: true,
                requirement_refs: vec![id("REQ-001")],
            }],
            requirement_refs: vec![id("REQ-001")],
        }],
        tasks: vec![Task {
            task_id: id("TASK-001"),
            description: "authorize the read-only tool".to_string(),
            goal_ref: Some(id("GOAL-001")),
            subtask_refs: Vec::new(),
        }],
        actions: vec![
            BehaviorAction::new(
                id("validate_request"),
                id("agent"),
                "validate_request",
                RiskClass::Low,
            ),
            BehaviorAction::new(
                id("dispatch_read_tool"),
                id("agent"),
                "dispatch_read_tool",
                RiskClass::Medium,
            ),
        ],
        states: vec![
            BehaviorState {
                state_id: id("CREATED"),
                name: "CREATED".to_string(),
                kind: StateKind::Initial,
                requirement_refs: vec![id("REQ-001")],
            },
            BehaviorState {
                state_id: id("WAITING_TOOL"),
                name: "WAITING_TOOL".to_string(),
                kind: StateKind::Waiting,
                requirement_refs: Vec::new(),
            },
            BehaviorState {
                state_id: id("DONE"),
                name: "DONE".to_string(),
                kind: StateKind::TerminalSuccess,
                requirement_refs: Vec::new(),
            },
        ],
        transitions: vec![first, message_trigger],
        interactions: vec![InteractionScenario {
            interaction_id: id("INT-001"),
            name: "read tool call".to_string(),
            message_refs: vec![id("MSG-001"), id("MSG-002")],
            state_ref: Some(id("WAITING_TOOL")),
        }],
        workflows: vec![Workflow {
            workflow_id: id("WF-001"),
            name: "bounded tool execution".to_string(),
            action_refs: vec![id("validate_request"), id("dispatch_read_tool")],
            transition_refs: vec![id("TR-001"), id("TR-002")],
        }],
        constraints: vec![BehaviorConstraint {
            constraint_id: id("CON-001"),
            description: "no dispatch outside WAITING_TOOL".to_string(),
            constraint_type: "prohibition".to_string(),
            expression: "dispatch_read_tool requires state == WAITING_TOOL".to_string(),
            evidence_requirement_refs: vec![id("EV-CAP")],
        }],
        evidence_requirements: vec![EvidenceRequirement {
            evidence_requirement_id: id("EV-CAP"),
            evidence_type: "runtime_observation".to_string(),
            source: "reference-runtime".to_string(),
            correlation_key: "execution_id".to_string(),
            integrity_requirement: "sha256".to_string(),
            trust_level: "runtime_observed".to_string(),
            required_for_completion: true,
            producer_kind: Some("runtime".to_string()),
        }],
        resources: vec![Resource {
            resource_id: id("RES-001"),
            kind: ResourceKind::ReadOnlyData,
            locator: "tool://read-only".to_string(),
            read_only: true,
        }],
        messages: vec![
            Message {
                message_id: id("MSG-001"),
                sender_ref: id("agent"),
                receiver_ref: id("tool"),
                direction: MessageDirection::Send,
                name: "READ_REQUEST".to_string(),
                payload_ref: None,
                state_ref: Some(id("WAITING_TOOL")),
            },
            Message {
                message_id: id("MSG-002"),
                sender_ref: id("tool"),
                receiver_ref: id("agent"),
                direction: MessageDirection::Receive,
                name: "READ_RESULT".to_string(),
                payload_ref: Some("payload:tool-result".to_string()),
                state_ref: Some(id("WAITING_TOOL")),
            },
        ],
        trace_links: vec![TraceLink {
            source: ElementRef::new(ElementRefKind::Action, &id("dispatch_read_tool")),
            target: ElementRef::new(ElementRefKind::Requirement, &id("REQ-001")),
            link_type: "satisfies".to_string(),
        }],
        extensions: BTreeMap::new(),
    }
}

#[test]
fn positive_package_round_trips_through_canonical_json() {
    let package = sample_package();
    let json = package.to_canonical_json().expect("serialize canonical ir");
    let restored = CanonicalIrPackage::from_json(&json).expect("deserialize canonical ir");

    assert_eq!(
        package, restored,
        "Serialization -> deserialization must be equivalent"
    );
    assert_eq!(
        package.digest(),
        restored.digest(),
        "Equivalent content must produce identical digests"
    );
    assert_ne!(Digest::of_str("other"), package.digest());
}

#[test]
fn positive_package_lookup_helpers_find_elements_by_id() {
    let package = sample_package();

    assert_eq!(
        package.state("WAITING_TOOL").map(|s| s.kind),
        Some(StateKind::Waiting)
    );
    assert!(package.state("NOT_A_STATE").is_none());
    assert_eq!(
        package.action("dispatch_read_tool").map(|a| a.risk_class),
        Some(RiskClass::Medium)
    );
    assert_eq!(package.actor("tool").map(|a| a.kind), Some(ActorKind::Tool));
    assert!(package.evidence_requirement("EV-CAP").is_some());
    assert!(package.evidence_requirement("EV-UNKNOWN").is_none());
}

#[test]
fn positive_known_element_ids_cover_every_collection() {
    let ids = sample_package().known_element_ids();

    for expected in [
        "agent:tool-agent",
        "REQ-001",
        "agent",
        "tool",
        "GOAL-001",
        "TASK-001",
        "validate_request",
        "CREATED",
        "TR-001",
        "INT-001",
        "WF-001",
        "CON-001",
        "EV-CAP",
        "RES-001",
        "MSG-001",
    ] {
        assert!(
            ids.iter().any(|id| id == expected),
            "Missing element `{expected}`"
        );
    }
}

#[test]
fn positive_transition_serializes_trigger_guard_and_refs() {
    let mut transition = transition(
        "TR-001",
        "CREATED",
        "READY",
        TransitionTrigger::Event("validate_request".to_string()),
    );
    transition.guard = Some(TransitionGuard::new("request is bounded"));
    transition.action_refs = vec![ElementRef::new(ElementRefKind::Action, &id("do_work"))];

    let value = serde_json::to_value(&transition).expect("serialize transition");

    assert_eq!(
        value["trigger"],
        serde_json::json!({"event": "validate_request"})
    );
    assert_eq!(value["guard"], serde_json::json!("request is bounded"));
    assert_eq!(value["action_refs"], serde_json::json!(["action:do_work"]));
    assert!(
        value.get("invariants").is_none(),
        "Empty collection fields must be omitted"
    );

    let restored: BehaviorTransition =
        serde_json::from_value(value).expect("deserialize transition");
    assert_eq!(restored, transition);
}

#[test]
fn positive_element_ref_round_trips_through_every_kind_prefix() {
    let kinds = [
        (ElementRefKind::Agent, "agent"),
        (ElementRefKind::Requirement, "requirement"),
        (ElementRefKind::Actor, "actor"),
        (ElementRefKind::Goal, "goal"),
        (ElementRefKind::Task, "task"),
        (ElementRefKind::Action, "action"),
        (ElementRefKind::State, "state"),
        (ElementRefKind::Transition, "transition"),
        (ElementRefKind::Interaction, "interaction"),
        (ElementRefKind::Workflow, "workflow"),
        (ElementRefKind::Constraint, "constraint"),
        (ElementRefKind::EvidenceRequirement, "evidence"),
    ];

    for (kind, prefix) in kinds {
        let reference = ElementRef::new(kind, &id("X1"));
        assert_eq!(reference.as_str(), format!("{prefix}:X1"));
        assert_eq!(reference.kind(), Some(kind));
        assert_eq!(reference.id(), "X1");
        assert_eq!(reference.to_string(), format!("{prefix}:X1"));
    }
}

#[test]
fn negative_unknown_element_ref_prefix_has_no_kind() {
    let reference = ElementRef::parse("mystery:thing");
    assert_eq!(reference.kind(), None);
    // With no valid prefix, the original text must not be lost, nor must the whole string be treated as anything other than an id
    assert_eq!(reference.as_str(), "mystery:thing");
    assert_eq!(reference.id(), "thing");
}

#[test]
fn negative_malformed_json_is_rejected() {
    assert!(CanonicalIrPackage::from_json("").is_err());
    assert!(CanonicalIrPackage::from_json("{}").is_err());
    assert!(CanonicalIrPackage::from_json("{\"package_id\": 42}").is_err());
    // Truncated structure: having only some required fields must also fail; no default filling
    assert!(CanonicalIrPackage::from_json(
        r#"{"package_id":"pkg:x","schema_version":"0.1.0","behavior_version":"0.1.0"}"#
    )
    .is_err());
}

#[test]
fn boundary_minimal_package_omits_empty_collections() {
    let mut package = sample_package();
    package.requirements.clear();
    package.actors.clear();
    package.goals.clear();
    package.tasks.clear();
    package.actions.clear();
    package.states.clear();
    package.transitions.clear();
    package.interactions.clear();
    package.workflows.clear();
    package.constraints.clear();
    package.evidence_requirements.clear();
    package.resources.clear();
    package.messages.clear();
    package.trace_links.clear();

    let json = package
        .to_canonical_json()
        .expect("serialize minimal package");
    let value: serde_json::Value = serde_json::from_str(&json).expect("json value");
    let object = value.as_object().expect("package serializes as object");

    let expected_keys = [
        "package_id",
        "schema_version",
        "behavior_version",
        "project_id",
        "agent_definition",
    ];
    assert_eq!(
        object.len(),
        expected_keys.len(),
        "Empty collections must not be serialized: {json}"
    );
    for key in expected_keys {
        assert!(object.contains_key(key), "Missing required field `{key}`");
    }

    let restored = CanonicalIrPackage::from_json(&json).expect("minimal package deserializes");
    assert!(restored.states.is_empty());
    assert!(restored.transitions.is_empty());
    assert_eq!(restored, package);
    assert_ne!(restored.digest(), sample_package().digest());
}

#[test]
fn boundary_trigger_names_are_stable_for_cross_model_comparison() {
    assert_eq!(
        TransitionTrigger::Event("authorize".to_string()).name(),
        "authorize"
    );
    assert_eq!(TransitionTrigger::Timeout.name(), "timeout");
    assert_eq!(TransitionTrigger::Unconditional.name(), "unconditional");
    assert_eq!(
        TransitionTrigger::Message(ElementRef::parse("message:MSG-002")).name(),
        "message:MSG-002"
    );
}

#[test]
fn boundary_element_ref_without_separator_keeps_whole_string_as_id() {
    let reference = ElementRef::parse("WAITING_TOOL");
    assert_eq!(reference.kind(), None);
    assert_eq!(reference.id(), "WAITING_TOOL");
    assert_eq!(reference.as_str(), "WAITING_TOOL");
}

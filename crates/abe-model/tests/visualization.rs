//! Visualization layer contract tests.
//!
//! Core invariants (ABE-ADR-011):
//! - visualization artifacts are always derived views and must not become the source of truth;
//! - semantic losses must be declared explicitly;
//! - artifacts must carry the source IR digest for traceability verification.

use abe_core::StableId;
use abe_domain::{AgentDefinition, AgentKind, StateKind};
use abe_ir::CanonicalIrPackage;
use abe_model::{
    MermaidBackend, ModelArtifactKind, ViewKind, VisualizationBackend, VisualizationDescriptor,
};

fn sample_ir() -> CanonicalIrPackage {
    use abe_domain::{
        Actor, ActorKind, BehaviorAction, BehaviorState, Message, MessageDirection, RiskClass,
    };
    use abe_ir::transition::BehaviorTransition;
    use abe_ir::transition::TransitionTrigger;
    use std::collections::BTreeMap;

    CanonicalIrPackage {
        package_id: StableId::new("pkg:test").unwrap(),
        schema_version: abe_core::Version::new(0, 1, 0),
        behavior_version: abe_core::Version::new(0, 1, 0),
        project_id: StableId::new("project:test").unwrap(),
        agent_definition: AgentDefinition::new(
            StableId::new("agent:test").unwrap(),
            "Test Agent",
            AgentKind::SimpleTool,
            "0.1.0",
        ),
        requirements: Vec::new(),
        actors: vec![
            Actor::new(StableId::new("user").unwrap(), "User", ActorKind::User),
            Actor::new(StableId::new("agent").unwrap(), "Agent", ActorKind::Agent),
        ],
        goals: Vec::new(),
        tasks: Vec::new(),
        actions: vec![BehaviorAction::new(
            StableId::new("dispatch").unwrap(),
            StableId::new("agent").unwrap(),
            "dispatch_read_tool",
            RiskClass::Low,
        )],
        states: vec![
            BehaviorState {
                state_id: StableId::new("CREATED").unwrap(),
                name: "CREATED".into(),
                kind: StateKind::Initial,
                requirement_refs: Vec::new(),
            },
            BehaviorState {
                state_id: StableId::new("SUCCEEDED").unwrap(),
                name: "SUCCEEDED".into(),
                kind: StateKind::TerminalSuccess,
                requirement_refs: Vec::new(),
            },
        ],
        transitions: vec![BehaviorTransition::new(
            StableId::new("t1").unwrap(),
            StableId::new("CREATED").unwrap(),
            StableId::new("SUCCEEDED").unwrap(),
            TransitionTrigger::Event("finish".into()),
        )],
        interactions: Vec::new(),
        workflows: Vec::new(),
        constraints: Vec::new(),
        evidence_requirements: Vec::new(),
        resources: Vec::new(),
        messages: vec![Message {
            message_id: StableId::new("m1").unwrap(),
            sender_ref: StableId::new("user").unwrap(),
            receiver_ref: StableId::new("agent").unwrap(),
            direction: MessageDirection::Send,
            name: "REQUEST".into(),
            payload_ref: None,
            state_ref: None,
        }],
        trace_links: Vec::new(),
        extensions: BTreeMap::new(),
    }
}

#[test]
fn descriptor_marks_output_as_derived_view() {
    let backend = MermaidBackend::new();
    let descriptor: VisualizationDescriptor = VisualizationBackend::descriptor(&backend);
    assert!(
        descriptor.is_derived_view,
        "visualization artifacts must be marked as derived views"
    );
    assert_eq!(descriptor.visualization_id, "mermaid");
}

#[test]
fn descriptor_declares_semantic_losses() {
    let backend = MermaidBackend::new();
    let descriptor = VisualizationBackend::descriptor(&backend);
    assert!(
        !descriptor.known_semantic_losses.is_empty(),
        "the visualization backend must explicitly declare the semantics it cannot express"
    );
}

#[test]
fn renders_sequence_view_with_actors_and_messages() {
    let backend = MermaidBackend::new();
    let ir = sample_ir();
    let artifact = VisualizationBackend::render(&backend, &ir, ViewKind::Sequence)
        .expect("sequence view renders");
    assert_eq!(artifact.kind, ModelArtifactKind::Mermaid);
    assert!(artifact.content.starts_with("sequenceDiagram"));
    assert!(artifact.content.contains("user->>agent: REQUEST"));
}

#[test]
fn renders_state_view_with_transitions() {
    let backend = MermaidBackend::new();
    let ir = sample_ir();
    let artifact =
        VisualizationBackend::render(&backend, &ir, ViewKind::State).expect("state view renders");
    assert!(artifact.content.starts_with("stateDiagram-v2"));
    assert!(artifact.content.contains("CREATED --> SUCCEEDED: finish"));
}

#[test]
fn artifact_carries_source_ir_digest_for_traceability() {
    let backend = MermaidBackend::new();
    let ir = sample_ir();
    let artifact = VisualizationBackend::render(&backend, &ir, ViewKind::Flowchart)
        .expect("flowchart view renders");
    assert_eq!(
        artifact.source_ir_digest,
        ir.digest(),
        "visualization artifacts must carry the source IR digest for traceability verification"
    );
}

#[test]
fn visualization_is_deterministic() {
    let backend = MermaidBackend::new();
    let ir = sample_ir();
    let a = VisualizationBackend::render(&backend, &ir, ViewKind::State).unwrap();
    let b = VisualizationBackend::render(&backend, &ir, ViewKind::State).unwrap();
    assert_eq!(a.content, b.content);
    assert_eq!(a.digest, b.digest);
}

#[test]
fn diagram_artifact_carries_derived_view_markers() {
    // At the artifact level (not just the descriptor) the derived-view declaration must be
    // carried: source_ir_digest + is_derived_view=true + non-empty known_semantic_losses.
    let backend = MermaidBackend::new();
    let ir = sample_ir();
    for view in ViewKind::all() {
        if !view.is_ir_derived() {
            continue;
        }
        let diagram = backend
            .render_diagram(&ir, view)
            .unwrap_or_else(|d| panic!("{view} renders: {d:?}"));
        assert!(
            diagram.is_derived_view,
            "{view} must be marked as a derived view"
        );
        assert_eq!(
            diagram.source_ir_digest.as_ref(),
            Some(&ir.digest()),
            "{view} must carry the source IR digest"
        );
        assert!(
            !diagram.known_semantic_losses.is_empty(),
            "{view} must declare semantic losses"
        );
        assert_eq!(diagram.source_facts_digest, None);
        assert_eq!(
            diagram.content_digest,
            abe_core::Digest::of_str(&diagram.content)
        );
        assert_eq!(diagram.schema_version, "1.0.0");
        assert_eq!(diagram.format, "mermaid");
        assert!(diagram.read_only, "{view} must be read-only");
        let expected_origin = format!("{}@{}", ir.package_id, ir.behavior_version);
        assert_eq!(
            diagram.origin_model.as_deref(),
            Some(expected_origin.as_str()),
            "{view} must carry its origin model"
        );
        diagram
            .validate_contract()
            .unwrap_or_else(|e| panic!("{view} artifact contract invalid: {e:?}"));
        // The file-backed artifact and the graph artifact must come from the same content (no two render paths drifting apart)
        let artifact = VisualizationBackend::render(&backend, &ir, view).expect("artifact renders");
        assert_eq!(artifact.content, diagram.content);
        assert_eq!(artifact.source_ir_digest, ir.digest());
        assert_eq!(artifact.kind, ModelArtifactKind::Mermaid);
    }
}

#[test]
fn all_declared_views_are_supported_by_the_mermaid_backend() {
    let backend = MermaidBackend::new();
    let descriptor = VisualizationBackend::descriptor(&backend);
    for view in ViewKind::all() {
        assert!(
            descriptor.supported_views.contains(&view),
            "the descriptor must declare support for the `{}` view",
            view.as_str()
        );
        assert_eq!(ViewKind::parse(view.as_str()), Some(view));
    }
}

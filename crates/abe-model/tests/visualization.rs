//! 可视化层契约测试。
//!
//! 核心不变式（ABE-ADR-011）：
//! - 可视化产物恒为派生视图，不得成为事实来源；
//! - 语义损失必须显式声明；
//! - 产物必须携带源 IR 摘要，可回溯核对。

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
    assert!(descriptor.is_derived_view, "可视化产物必须标记为派生视图");
    assert_eq!(descriptor.visualization_id, "mermaid");
}

#[test]
fn descriptor_declares_semantic_losses() {
    let backend = MermaidBackend::new();
    let descriptor = VisualizationBackend::descriptor(&backend);
    assert!(
        !descriptor.known_semantic_losses.is_empty(),
        "可视化后端必须显式声明它无法表达的语义"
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
        "可视化产物必须携带源 IR 摘要以便回溯核对"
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

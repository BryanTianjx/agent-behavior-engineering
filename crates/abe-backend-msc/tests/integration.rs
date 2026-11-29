//! `abe-backend-msc` integration tests: generation, parsing, and validation of the IR ↔ MSC subset.
//!
//! Covers the three categories of cases required by ABE-ENG-001 §4:
//! - Positive: generate participants and messages, parse back to an internal AST, pass validation, and preserve message names across round trips;
//! - Negative: malformed message lines must not be fabricated into valid interactions, and must return a visible ABE-PARSE-001
//!   error-level diagnostic (ABE-BUG-01 D1);
//! - Boundary: an IR with no messages produces only a skeleton (with a mapping warning), empty input produces no nodes but surfaces
//!   a warning diagnostic, and comments and declaration lines such as `hscale` are ignored (ABE-BUG-01 D3).

use std::collections::BTreeMap;

use abe_core::{Digest, Severity, StableId, Version};
use abe_domain::{Actor, ActorKind, AgentDefinition, AgentKind, Message, MessageDirection};
use abe_ir::package::InteractionScenario;
use abe_ir::CanonicalIrPackage;
use abe_model::{BackendOptions, ModelArtifact, ModelArtifactKind, ModelBackend, ParseOptions};

use abe_backend_msc::{parse_msc, MscBackend};

fn id(raw: &str) -> StableId {
    StableId::new(raw).expect("valid stable id")
}

fn message(message_id: &str, sender: &str, receiver: &str, name: &str) -> Message {
    Message {
        message_id: id(message_id),
        sender_ref: id(sender),
        receiver_ref: id(receiver),
        direction: MessageDirection::Send,
        name: name.to_string(),
        payload_ref: None,
        state_ref: None,
    }
}

/// An IR with an interaction scenario: `INT-001` references two messages.
fn ir_with_interaction() -> CanonicalIrPackage {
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
        requirements: Vec::new(),
        actors: vec![
            Actor::new(id("agent"), "Tool Agent", ActorKind::Agent),
            Actor::new(id("tool"), "Read-only Tool", ActorKind::Tool),
        ],
        goals: Vec::new(),
        tasks: Vec::new(),
        actions: Vec::new(),
        states: Vec::new(),
        transitions: Vec::new(),
        interactions: vec![InteractionScenario {
            interaction_id: id("INT-001"),
            name: "read tool call".to_string(),
            message_refs: vec![id("MSG-001"), id("MSG-002")],
            state_ref: None,
        }],
        workflows: Vec::new(),
        constraints: Vec::new(),
        evidence_requirements: Vec::new(),
        resources: Vec::new(),
        messages: vec![
            message("MSG-001", "agent", "tool", "READ_REQUEST"),
            message("MSG-002", "tool", "agent", "READ_RESULT"),
        ],
        trace_links: Vec::new(),
        extensions: BTreeMap::new(),
    }
}

/// An IR with no messages / interaction scenarios (boundary).
fn ir_without_messages() -> CanonicalIrPackage {
    let mut ir = ir_with_interaction();
    ir.messages.clear();
    ir.interactions.clear();
    ir
}

fn artifact(content: &str) -> ModelArtifact {
    ModelArtifact::new(
        id("artifact:msc:input.msc"),
        ModelArtifactKind::Msc,
        "msc",
        "0.1.0",
        content,
        Digest::of_str("ir"),
        "0.1.0",
    )
}

#[test]
fn positive_parse_manual_artifact_from_raw_text() {
    let backend = MscBackend::new();
    let document = backend
        .parse(
            &artifact("msc\n  agent => tool : PING\n"),
            &ParseOptions::default(),
        )
        .expect("parse manual artifact");

    assert_eq!(document.ast.messages.len(), 1);
    assert_eq!(document.ast.messages[0].node.name, "PING");
}

#[test]
fn positive_generate_emits_participants_messages_and_provenance() {
    let backend = MscBackend::new();
    let ir = ir_with_interaction();
    let options = BackendOptions {
        target_name: Some("tool-flow.msc".to_string()),
        extra: Vec::new(),
    };

    let generated = backend.generate(&ir, &options).expect("generate msc");
    let content = &generated.artifact.content;

    assert_eq!(generated.artifact.kind, ModelArtifactKind::Msc);
    assert_eq!(generated.artifact.backend_id, "msc");
    assert_eq!(
        generated.artifact.artifact_id.as_str(),
        "artifact:msc:tool-flow.msc"
    );
    assert_eq!(generated.artifact.source_ir_digest, ir.digest());
    assert_eq!(generated.artifact.digest, Digest::of_str(content));
    assert!(
        generated.diagnostics.is_empty(),
        "valid IR should have no conversion diagnostics"
    );

    assert!(
        content.contains("msc"),
        "must declare the msc header: {content}"
    );
    assert!(
        content.contains("agent [Tool Agent]"),
        "must declare participants: {content}"
    );
    assert!(
        content.contains("tool [Read-only Tool]"),
        "must declare participants: {content}"
    );
    assert!(content.contains("agent => tool : READ_REQUEST"));
    assert!(content.contains("tool => agent : READ_RESULT"));
    assert!(content.contains(&format!("source_ir_digest {}", ir.digest())));
}

#[test]
fn positive_parse_recovers_messages_and_participants() {
    let backend = MscBackend::new();
    let generated = backend
        .generate(&ir_with_interaction(), &BackendOptions::default())
        .expect("generate");
    let document = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse generated msc");

    assert_eq!(document.backend_id, "msc");
    assert!(
        document.diagnostics.is_empty(),
        "valid generated output should not produce parsing diagnostics: {:?}",
        document.diagnostics
    );
    assert_eq!(document.ast.messages.len(), 2);
    let request = document
        .ast
        .message("MSG-001")
        .expect("message node present");
    assert_eq!(request.sender, id("agent"));
    assert_eq!(request.receiver, id("tool"));
    assert_eq!(request.node.name, "READ_REQUEST");
    assert_eq!(
        request.node.ir_element_ref,
        Some(id("MSG-001")),
        "message identifiers must be traceable back to IR `MSG-*`"
    );

    // Participant declarations enter the AST in the declaration order of the generated artifact (identifier + display name).
    let participants: Vec<(&str, &str)> = document
        .ast
        .participants
        .iter()
        .map(|participant| (participant.node_id.as_str(), participant.name.as_str()))
        .collect();
    assert_eq!(
        participants,
        vec![("agent", "Tool Agent"), ("tool", "Read-only Tool")]
    );
}

#[test]
fn positive_validate_accepts_generated_model() {
    let backend = MscBackend::new();
    let generated = backend
        .generate(&ir_with_interaction(), &BackendOptions::default())
        .expect("generate");
    let document = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse");
    let report = backend.validate(&document).expect("validate");

    assert!(report.passed);
    assert!(report.diagnostics.is_empty());
}

#[test]
fn positive_capability_check_reports_supported_ir() {
    let backend = MscBackend::new();
    let report = backend.check_capabilities(&ir_with_interaction());

    assert!(report.supported);
    assert!(report.missing_features.is_empty());
    assert!(report.diagnostics.is_empty());

    let descriptor = backend.descriptor();
    assert_eq!(descriptor.backend_id, "msc");
    assert_eq!(
        descriptor.supported_language_version,
        abe_backend_msc::MSC_SUBSET_VERSION,
        "the descriptor must echo the subset version constant"
    );
    assert_ne!(
        descriptor.supported_language_version, "0.1.0",
        "message lines already carry the mandatory identifier token; the subset version must not remain at 0.1.0 (QA-R2-003)"
    );
    assert!(descriptor.supports(abe_model::BackendCapability::RoundTrip));
    assert!(descriptor
        .known_semantic_losses
        .iter()
        .any(|l| l.contains("guards")));
}

#[test]
fn positive_round_trip_preserves_message_names() {
    let backend = MscBackend::new();
    let ir = ir_with_interaction();
    let generated = backend
        .generate(&ir, &BackendOptions::default())
        .expect("generate");
    let document = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse");

    let mut names: Vec<&str> = document
        .ast
        .messages
        .iter()
        .map(|m| m.node.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, vec!["READ_REQUEST", "READ_RESULT"]);
}

#[test]
fn negative_parse_does_not_invent_messages_from_malformed_lines() {
    // Negative input: `agent => : READ_REQUEST` (missing receiver).
    // ABE-BUG-01 D1: malformed message lines must return an ABE-PARSE-001 error-level diagnostic rather than
    // silently succeeding with an empty AST; `Err` also ensures no receiver or message node is fabricated.
    let diagnostics = parse_msc("msc\nagent => : READ_REQUEST\n")
        .expect_err("malformed message line must return an Err diagnostic");

    let blocking: Vec<_> = diagnostics.iter().filter(|d| d.is_blocking()).collect();
    assert_eq!(
        blocking.len(),
        1,
        "only one blocking diagnostic expected: {:?}",
        diagnostics
    );
    assert_eq!(blocking[0].code.to_string(), "ABE-PARSE-001");
    assert_eq!(blocking[0].severity, Severity::Error);
    assert!(
        blocking[0].message.contains("line 2"),
        "the diagnostic should locate the specific line: {}",
        blocking[0].message
    );
}

#[test]
fn negative_validate_flags_self_message_but_does_not_block() {
    let backend = MscBackend::new();
    let document = parse_msc("agent => agent : SELF\n").expect("parse");
    assert_eq!(document.ast.messages.len(), 1);

    let report = backend.validate(&document).expect("validate");

    assert!(
        report.passed,
        "a self-loop message is only a semantic degradation and should not block"
    );
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code.to_string(), "ABE-MAP-003");
    assert_eq!(report.diagnostics[0].severity, Severity::Warning);
    assert_eq!(
        report.diagnostics[0].element_refs,
        vec!["message:SELF".to_string()]
    );
}

#[test]
fn boundary_generate_without_messages_emits_mapping_warning() {
    let backend = MscBackend::new();
    let generated = backend
        .generate(&ir_without_messages(), &BackendOptions::default())
        .expect("generate empty msc");

    assert!(generated.artifact.content.contains("msc"));
    assert!(
        !generated.artifact.content.contains("=>"),
        "must not fabricate interactions when there are no messages"
    );
    assert_eq!(generated.diagnostics.len(), 1);
    assert_eq!(generated.diagnostics[0].code.to_string(), "ABE-MAP-002");
    assert_eq!(generated.diagnostics[0].severity, Severity::Warning);
}

#[test]
fn boundary_parse_empty_input_yields_empty_ast_with_warning() {
    // ABE-BUG-01 D1: the ABE-PARSE-002 warning for empty input was previously discarded; it is now attached to
    // `ModelDocument::diagnostics`; successful parsing does not mean no diagnostics.
    let document = parse_msc("# only a comment\n").expect("parse empty input");

    assert!(document.ast.is_empty());
    assert_eq!(document.backend_id, "msc");
    assert_eq!(document.diagnostics.len(), 1, "{:?}", document.diagnostics);
    assert_eq!(document.diagnostics[0].code.to_string(), "ABE-PARSE-002");
    assert_eq!(document.diagnostics[0].severity, Severity::Warning);
}

#[test]
fn boundary_parse_does_not_treat_hscale_directive_as_participant() {
    // ABE-BUG-01 D3: `  hscale auto` in the generated artifact is a declaration line, not a participant.
    // Regression visibility of the discrimination: if `hscale` were treated as a participant, the input would be seen as "having participants",
    // and the ABE-PARSE-002 warning would not appear — this case uses that warning to pin down the line-type discrimination.
    let document = parse_msc("msc\n  hscale auto\n---\n").expect("parse directive-only input");

    assert!(
        document.ast.is_empty(),
        "declaration lines must not produce AST nodes"
    );
    assert_eq!(document.diagnostics.len(), 1, "{:?}", document.diagnostics);
    assert_eq!(document.diagnostics[0].code.to_string(), "ABE-PARSE-002");
    assert!(
        document.diagnostics[0]
            .message
            .contains("neither participants"),
        "`hscale` must not be registered as a participant: {}",
        document.diagnostics[0].message
    );
}

#[test]
fn boundary_parse_ignores_comments_and_blank_lines() {
    let document =
        parse_msc("# comment\n\nmsc\n---\n  // another comment\n  agent => tool : PING\n")
            .expect("parse");

    assert_eq!(document.ast.messages.len(), 1);
    assert_eq!(document.ast.messages[0].node.name, "PING");
    assert_eq!(document.ast.messages[0].sender, id("agent"));
}

#[test]
fn boundary_parse_handles_participant_declarations_without_messages() {
    let document = parse_msc("msc\n  agent\n  tool\n---\n").expect("parse declarations only");

    assert!(document.ast.messages.is_empty());
    assert!(document.ast.states.is_empty());
    assert!(document.ast.transitions.is_empty());
    assert_eq!(
        document
            .ast
            .participants
            .iter()
            .map(|participant| participant.node_id.as_str())
            .collect::<Vec<_>>(),
        vec!["agent", "tool"],
        "participant declarations must enter the AST in declaration order"
    );
    assert!(
        document.diagnostics.is_empty(),
        "participant declarations are valid input and should not produce diagnostics: {:?}",
        document.diagnostics
    );
}

#[test]
fn positive_artifact_parse_is_deterministic() {
    let backend = MscBackend::new();
    let generated = backend
        .generate(&ir_with_interaction(), &BackendOptions::default())
        .expect("generate");
    let first = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse once");
    let second = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse twice");

    assert_eq!(
        first, second,
        "repeated parsing of the same artifact must yield the same AST (determinism)"
    );
}

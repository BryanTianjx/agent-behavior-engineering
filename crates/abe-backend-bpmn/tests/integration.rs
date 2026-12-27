//! `abe-backend-bpmn` integration tests: generation, parsing, and validation of the IR ↔ BPMN 2.0 XML subset.
//!
//! Covers the three categories of cases required by ABE-ENG-001 §4:
//! - Positive: actions generate `<task>`, extension field `abe:irElementRef`, and sequence flows; after parsing, IR references are recoverable;
//! - Negative: malformed XML and illegal activity identifiers must produce error-level diagnostics (no silent success);
//! - Boundary: an IR with no actions produces only a skeleton, an empty-document warning, and model validation with no activity nodes degrades to a warning.

use std::collections::BTreeMap;

use abe_core::{Digest, Severity, StableId, Version};
use abe_domain::{
    Actor, ActorKind, AgentDefinition, AgentKind, BehaviorAction, BehaviorState, RetryClass,
    RiskClass, StateKind,
};
use abe_ir::package::Workflow;
use abe_ir::{
    BehaviorTransition, CanonicalIrPackage, ElementRef, ElementRefKind, TransitionTrigger,
};
use abe_model::{
    BackendOptions, ModelArtifact, ModelArtifactKind, ModelAst, ModelBackend, ModelDocument,
    ParseOptions,
};

use abe_backend_bpmn::{parse_bpmn, BpmnBackend, BPMN_SUBSET_VERSION};

#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn id(raw: &str) -> StableId {
    StableId::new(raw).expect("valid stable id")
}

fn action(action_id: &str, name: &str) -> BehaviorAction {
    let mut action = BehaviorAction::new(id(action_id), id("agent"), name, RiskClass::Low);
    action.retry_class = RetryClass::Safe;
    action
}

fn state(state_id: &str, kind: StateKind) -> BehaviorState {
    BehaviorState {
        state_id: id(state_id),
        name: state_id.to_string(),
        kind,
        requirement_refs: Vec::new(),
    }
}

/// An IR with a workflow declaration: two actions + two transitions.
fn ir_with_workflow() -> CanonicalIrPackage {
    let mut first = BehaviorTransition::new(
        id("TR-001"),
        id("CREATED"),
        id("RUNNING"),
        TransitionTrigger::Event("do_work".to_string()),
    );
    first.action_refs = vec![ElementRef::new(ElementRefKind::Action, &id("do_work"))];

    let mut second = BehaviorTransition::new(
        id("TR-002"),
        id("RUNNING"),
        id("DONE"),
        TransitionTrigger::Event("review".to_string()),
    );
    second.action_refs = vec![ElementRef::new(ElementRefKind::Action, &id("review"))];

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
        actors: vec![Actor::new(id("agent"), "Tool Agent", ActorKind::Agent)],
        goals: Vec::new(),
        tasks: Vec::new(),
        actions: vec![action("do_work", "do_work"), action("review", "review")],
        states: vec![
            state("CREATED", StateKind::Initial),
            state("RUNNING", StateKind::Normal),
            state("DONE", StateKind::TerminalSuccess),
        ],
        transitions: vec![first, second],
        interactions: Vec::new(),
        workflows: vec![Workflow {
            workflow_id: id("WF-001"),
            name: "bounded tool execution".to_string(),
            action_refs: vec![id("do_work"), id("review")],
            transition_refs: vec![id("TR-001"), id("TR-002")],
        }],
        constraints: Vec::new(),
        evidence_requirements: Vec::new(),
        resources: Vec::new(),
        messages: Vec::new(),
        trace_links: Vec::new(),
        extensions: BTreeMap::new(),
    }
}

/// An IR with no actions or workflows (boundary).
fn ir_without_actions() -> CanonicalIrPackage {
    let mut ir = ir_with_workflow();
    ir.actions.clear();
    ir.workflows.clear();
    ir.transitions.clear();
    ir
}

fn artifact(content: &str) -> ModelArtifact {
    ModelArtifact::new(
        id("artifact:bpmn:input.bpmn"),
        ModelArtifactKind::Bpmn,
        "bpmn",
        "0.1.0",
        content,
        Digest::of_str("ir"),
        "0.1.0",
    )
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn positive_parse_hand_written_artifact_recovers_ir_element_ref() {
    let backend = BpmnBackend::new();
    let xml = "<definitions xmlns:abe=\"https://abe.dev/bpmn/extension\"><process id=\"P\">\
               <task id=\"Task_a\" name=\"a\"><extensionElements>\
               <abe:irElementRef kind=\"action\" id=\"a\"/></extensionElements></task>\
               </process></definitions>";

    let document = backend
        .parse(&artifact(xml), &ParseOptions::default())
        .expect("parse hand-written bpmn");

    assert_eq!(document.ast.messages.len(), 1);
    assert_eq!(
        document.ast.messages[0].node.ir_element_ref,
        Some(id("a")),
        "must map abe:irElementRef back to the IR action identifier"
    );
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn positive_generate_emits_tasks_extension_refs_and_flows() {
    let backend = BpmnBackend::new();
    let ir = ir_with_workflow();
    let options = BackendOptions {
        target_name: Some("tool-process.bpmn".to_string()),
        extra: Vec::new(),
    };

    let generated = backend.generate(&ir, &options).expect("generate bpmn");
    let content = &generated.artifact.content;

    assert_eq!(generated.artifact.kind, ModelArtifactKind::Bpmn);
    assert_eq!(generated.artifact.backend_id, "bpmn");
    assert_eq!(generated.artifact.source_ir_digest, ir.digest());
    assert!(generated.diagnostics.is_empty());

    assert!(content.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(content.contains(&format!("subset {BPMN_SUBSET_VERSION}")));
    assert!(content.contains("xmlns:abe=\"https://abe.dev/bpmn/extension\""));
    assert!(content.contains("<task id=\"Task_do_work\" name=\"do_work\">"));
    assert!(content.contains("<abe:irElementRef kind=\"action\" id=\"do_work\"/>"));
    assert!(content.contains("<sequenceFlow id=\"Flow_1\""));
    assert!(content.contains("</definitions>"));
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn positive_parse_recovers_activities_and_ir_element_refs() {
    let backend = BpmnBackend::new();
    let generated = backend
        .generate(&ir_with_workflow(), &BackendOptions::default())
        .expect("generate");
    let document = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse generated bpmn");

    assert_eq!(document.backend_id, "bpmn");
    assert!(
        document.diagnostics.is_empty(),
        "valid generated output should not produce parsing diagnostics: {:?}",
        document.diagnostics
    );
    assert_eq!(
        document.ast.messages.len(),
        2,
        "each action must be parsed as an activity node"
    );

    let do_work = document
        .ast
        .message("Task_do_work")
        .expect("Task_do_work parsed");
    assert_eq!(do_work.node.name, "do_work");
    assert_eq!(do_work.node.ir_element_ref, Some(id("do_work")));
    assert_eq!(do_work.sender, do_work.receiver);
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn positive_validate_accepts_generated_model() {
    let backend = BpmnBackend::new();
    let generated = backend
        .generate(&ir_with_workflow(), &BackendOptions::default())
        .expect("generate");
    let document = backend
        .parse(&generated.artifact, &ParseOptions::default())
        .expect("parse");
    let report = backend.validate(&document).expect("validate");

    assert!(report.passed);
    assert!(report.diagnostics.is_empty());
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn negative_parse_malformed_xml_returns_parse_diagnostics() {
    // Negative input: end tag does not match start tag.
    // ABE-BUG-01 D1: `parse_bpmn` must collect diagnostics before deciding what to return; malformed XML must not be
    // silently accepted. Blocking diagnostics (ABE-PARSE-002) must go through `Err` so the caller sees the code and severity.
    let diagnostics = parse_bpmn("<?xml version=\"1.0\"?><definitions></wrong>")
        .expect_err("malformed XML must return an Err diagnostic, not silently succeed");

    let blocking: Vec<_> = diagnostics.iter().filter(|d| d.is_blocking()).collect();
    assert_eq!(
        blocking.len(),
        1,
        "malformed XML must produce exactly one blocking diagnostic"
    );
    assert_eq!(blocking[0].code.to_string(), "ABE-PARSE-002");
    assert_eq!(blocking[0].severity, Severity::Error);
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn negative_parse_does_not_register_illegal_activity_identifier() {
    // ABE-BUG-01 D1: diagnostics for illegal activity identifiers were previously discarded; they must now be returned as ABE-PARSE-001
    // error-level diagnostics, and the activity node must not be registered (Err does not hand out a half-built document).
    let diagnostics = parse_bpmn("<definitions><task id=\"bad id\"></task></definitions>")
        .expect_err("illegal activity identifier must return an Err diagnostic");

    let blocking: Vec<_> = diagnostics.iter().filter(|d| d.is_blocking()).collect();
    assert_eq!(
        blocking.len(),
        1,
        "only one blocking diagnostic expected: {:?}",
        diagnostics
    );
    assert_eq!(blocking[0].code.to_string(), "ABE-PARSE-001");
    assert_eq!(blocking[0].severity, Severity::Error);
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn negative_validate_warns_when_no_activity_is_parsed() {
    let backend = BpmnBackend::new();
    let document = parse_bpmn("<definitions></definitions>").expect("parse empty definitions");
    let report = backend.validate(&document).expect("validate");

    assert!(
        report.passed,
        "no activity nodes is a diagnosable degradation and should not block"
    );
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code.to_string(), "ABE-MAP-005");
    assert_eq!(report.diagnostics[0].severity, Severity::Warning);
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn boundary_parse_empty_document_yields_empty_ast_with_warning() {
    // ABE-BUG-01 D1: warnings for an empty document (ABE-PARSE-003) were previously discarded; they are now attached to
    // `ModelDocument::diagnostics` — successful parsing does not mean no diagnostics.
    let document = parse_bpmn("").expect("parse empty input");

    assert!(document.ast.is_empty());
    assert_eq!(document.backend_id, "bpmn");
    assert_eq!(document.diagnostics.len(), 1, "{:?}", document.diagnostics);
    assert_eq!(document.diagnostics[0].code.to_string(), "ABE-PARSE-003");
    assert_eq!(document.diagnostics[0].severity, Severity::Warning);
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn boundary_generate_without_actions_keeps_valid_skeleton() {
    let backend = BpmnBackend::new();
    let generated = backend
        .generate(&ir_without_actions(), &BackendOptions::default())
        .expect("generate empty bpmn");
    let content = &generated.artifact.content;

    assert!(content.contains("<definitions"));
    assert!(content.contains("<process id=\"Process_ABE\""));
    assert!(content.contains("</process>"));
    assert!(
        !content.contains("<task "),
        "must not fabricate activity nodes when there are no actions: {content}"
    );
    assert!(
        !content.contains("<sequenceFlow "),
        "must not fabricate sequence flows when there are no workflows"
    );
    assert!(generated.diagnostics.is_empty());
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn boundary_parse_truncated_document_yields_no_activities_but_reports_warnings() {
    // ABE-BUG-01 D1: unclosed activities (ABE-PARSE-004) and empty documents (ABE-PARSE-003) are both
    // non-blocking warnings that must be surfaced with the document rather than discarded.
    let document = parse_bpmn("<definitions><task id=\"T1\">").expect("parse truncated document");

    assert!(
        document.ast.is_empty(),
        "unclosed activities must not be registered: {:?}",
        document.ast
    );
    let codes: Vec<String> = document
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert!(
        codes.contains(&"ABE-PARSE-004".to_string()),
        "unclosed activities must produce ABE-PARSE-004: {codes:?}"
    );
    assert!(
        document
            .diagnostics
            .iter()
            .all(|d| d.severity == Severity::Warning),
        "unclosed / empty documents are warning-level and should not block: {:?}",
        document.diagnostics
    );
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn boundary_parse_is_deterministic_for_same_input() {
    let xml = BpmnBackend::new()
        .generate(&ir_with_workflow(), &BackendOptions::default())
        .expect("generate")
        .artifact
        .content;

    let first: ModelDocument = parse_bpmn(&xml).expect("parse once");
    let second: ModelAst = parse_bpmn(&xml).expect("parse twice").ast;

    assert_eq!(
        first.ast, second,
        "repeated parsing of the same input must yield the same AST"
    );
}

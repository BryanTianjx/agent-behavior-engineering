//! `abe-backend-bpmn` 集成测试：IR ↔ BPMN 2.0 XML 子集的生成、解析与校验。
//!
//! 覆盖 ABE-ENG-001 §4 要求的三类用例：
//! - 正向：动作生成 `<task>`、扩展字段 `abe:irElementRef`、顺序流，解析后可回溯 IR 引用；
//! - 负向：畸形 XML 与非法活动标识必须产生 error 级诊断（不得静默成功）；
//! - 边界：无动作的 IR 只产出骨架、空文档告警、无活动节点的模型校验降级为告警。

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

/// 一份带工作流声明的 IR：两个动作 + 两条转换。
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

/// 没有动作与工作流的 IR（边界）。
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
        "必须把 abe:irElementRef 映射回 IR 动作标识"
    );
}

#[test]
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
        "合法生成物不应产生解析诊断：{:?}",
        document.diagnostics
    );
    assert_eq!(
        document.ast.messages.len(),
        2,
        "每个动作必须被解析为一个活动节点"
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
fn negative_parse_malformed_xml_returns_parse_diagnostics() {
    // 负向输入：结束标签与开始标签不匹配。
    // ABE-BUG-01 D1：`parse_bpmn` 必须先收集诊断再决定返回，畸形 XML 不得被
    // 静默接受。阻断级诊断（ABE-PARSE-002）必须走 `Err`，让调用方看到代码与级别。
    let diagnostics = parse_bpmn("<?xml version=\"1.0\"?><definitions></wrong>")
        .expect_err("畸形 XML 必须返回 Err 诊断，不得静默成功");

    let blocking: Vec<_> = diagnostics.iter().filter(|d| d.is_blocking()).collect();
    assert_eq!(blocking.len(), 1, "畸形 XML 必须产生恰好一条阻断诊断");
    assert_eq!(blocking[0].code.to_string(), "ABE-PARSE-002");
    assert_eq!(blocking[0].severity, Severity::Error);
}

#[test]
fn negative_parse_does_not_register_illegal_activity_identifier() {
    // ABE-BUG-01 D1：非法活动标识过去的诊断被丢弃；现在必须以 ABE-PARSE-001
    // 的 error 级诊断返回，且不得登记活动节点（Err 不交出半成品文档）。
    let diagnostics = parse_bpmn("<definitions><task id=\"bad id\"></task></definitions>")
        .expect_err("非法活动标识必须返回 Err 诊断");

    let blocking: Vec<_> = diagnostics.iter().filter(|d| d.is_blocking()).collect();
    assert_eq!(blocking.len(), 1, "只应有一条阻断诊断：{:?}", diagnostics);
    assert_eq!(blocking[0].code.to_string(), "ABE-PARSE-001");
    assert_eq!(blocking[0].severity, Severity::Error);
}

#[test]
fn negative_validate_warns_when_no_activity_is_parsed() {
    let backend = BpmnBackend::new();
    let document = parse_bpmn("<definitions></definitions>").expect("parse empty definitions");
    let report = backend.validate(&document).expect("validate");

    assert!(report.passed, "无活动节点属于可诊断的降级，不应阻断");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code.to_string(), "ABE-MAP-005");
    assert_eq!(report.diagnostics[0].severity, Severity::Warning);
}

#[test]
fn boundary_parse_empty_document_yields_empty_ast_with_warning() {
    // ABE-BUG-01 D1：空文档的告警（ABE-PARSE-003）过去被丢弃，现在挂在
    // `ModelDocument::diagnostics` 上 —— 解析成功不等于无诊断。
    let document = parse_bpmn("").expect("parse empty input");

    assert!(document.ast.is_empty());
    assert_eq!(document.backend_id, "bpmn");
    assert_eq!(document.diagnostics.len(), 1, "{:?}", document.diagnostics);
    assert_eq!(document.diagnostics[0].code.to_string(), "ABE-PARSE-003");
    assert_eq!(document.diagnostics[0].severity, Severity::Warning);
}

#[test]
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
        "无动作时不得伪造活动节点：{content}"
    );
    assert!(
        !content.contains("<sequenceFlow "),
        "无工作流时不得伪造顺序流"
    );
    assert!(generated.diagnostics.is_empty());
}

#[test]
fn boundary_parse_truncated_document_yields_no_activities_but_reports_warnings() {
    // ABE-BUG-01 D1：未闭合活动（ABE-PARSE-004）与空文档（ABE-PARSE-003）都是
    // 非阻断告警，必须随文档一起透出，而不是被丢弃。
    let document = parse_bpmn("<definitions><task id=\"T1\">").expect("parse truncated document");

    assert!(
        document.ast.is_empty(),
        "未闭合的活动不得被登记：{:?}",
        document.ast
    );
    let codes: Vec<String> = document
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert!(
        codes.contains(&"ABE-PARSE-004".to_string()),
        "未闭合活动必须产生 ABE-PARSE-004：{codes:?}"
    );
    assert!(
        document
            .diagnostics
            .iter()
            .all(|d| d.severity == Severity::Warning),
        "未闭合 / 空文档属于告警级，不应阻断：{:?}",
        document.diagnostics
    );
}

#[test]
fn boundary_parse_is_deterministic_for_same_input() {
    let xml = BpmnBackend::new()
        .generate(&ir_with_workflow(), &BackendOptions::default())
        .expect("generate")
        .artifact
        .content;

    let first: ModelDocument = parse_bpmn(&xml).expect("parse once");
    let second: ModelAst = parse_bpmn(&xml).expect("parse twice").ast;

    assert_eq!(first.ast, second, "同一输入重复解析必须得到相同 AST");
}

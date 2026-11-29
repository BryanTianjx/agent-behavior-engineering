//! `abe-backend-msc` 集成测试：IR ↔ MSC 子集的生成、解析与校验。
//!
//! 覆盖 ABE-ENG-001 §4 要求的三类用例：
//! - 正向：生成参与者与消息、解析回内部 AST、校验通过、往返保持消息名；
//! - 负向：畸形消息行不得被凭空补成合法交互，且必须返回可见的 ABE-PARSE-001
//!   error 级诊断（ABE-BUG-01 D1）；
//! - 边界：无消息的 IR 只产出骨架（并给出映射告警）、空输入不产生节点但透出
//!   告警诊断、注释与 `hscale` 等声明行被忽略（ABE-BUG-01 D3）。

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

/// 一份带交互场景的 IR：`INT-001` 引用两条消息。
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

/// 一份没有任何消息 / 交互场景的 IR（边界）。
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
    assert!(generated.diagnostics.is_empty(), "合法 IR 不应有转换诊断");

    assert!(content.contains("msc"), "必须声明 msc 头：{content}");
    assert!(
        content.contains("agent [Tool Agent]"),
        "必须声明参与者：{content}"
    );
    assert!(
        content.contains("tool [Read-only Tool]"),
        "必须声明参与者：{content}"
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
        "合法生成物不应产生解析诊断：{:?}",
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
        "消息标识必须能回溯到 IR `MSG-*`"
    );

    // 参与者声明按生成物的声明顺序进入 AST（标识 + 显示名）。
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
        "描述符必须回显子集版本常量"
    );
    assert_ne!(
        descriptor.supported_language_version, "0.1.0",
        "消息行已带必选标识记号，子集版本不得停在 0.1.0（QA-R2-003）"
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
    // 负向输入：`agent => : READ_REQUEST`（缺少接收方）。
    // ABE-BUG-01 D1：畸形消息行必须返回 ABE-PARSE-001 的 error 级诊断，而不是
    // 带着空 AST 静默成功；`Err` 同时保证不会凭空补出接收方或消息节点。
    let diagnostics =
        parse_msc("msc\nagent => : READ_REQUEST\n").expect_err("畸形消息行必须返回 Err 诊断");

    let blocking: Vec<_> = diagnostics.iter().filter(|d| d.is_blocking()).collect();
    assert_eq!(blocking.len(), 1, "只应有一条阻断诊断：{:?}", diagnostics);
    assert_eq!(blocking[0].code.to_string(), "ABE-PARSE-001");
    assert_eq!(blocking[0].severity, Severity::Error);
    assert!(
        blocking[0].message.contains("line 2"),
        "诊断应定位到具体行：{}",
        blocking[0].message
    );
}

#[test]
fn negative_validate_flags_self_message_but_does_not_block() {
    let backend = MscBackend::new();
    let document = parse_msc("agent => agent : SELF\n").expect("parse");
    assert_eq!(document.ast.messages.len(), 1);

    let report = backend.validate(&document).expect("validate");

    assert!(report.passed, "自环消息只是语义降级，不应阻断");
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
        "无消息时不得伪造交互"
    );
    assert_eq!(generated.diagnostics.len(), 1);
    assert_eq!(generated.diagnostics[0].code.to_string(), "ABE-MAP-002");
    assert_eq!(generated.diagnostics[0].severity, Severity::Warning);
}

#[test]
fn boundary_parse_empty_input_yields_empty_ast_with_warning() {
    // ABE-BUG-01 D1：空输入的 ABE-PARSE-002 告警过去被丢弃，现在挂在
    // `ModelDocument::diagnostics` 上；解析成功不等于没有诊断。
    let document = parse_msc("# only a comment\n").expect("parse empty input");

    assert!(document.ast.is_empty());
    assert_eq!(document.backend_id, "msc");
    assert_eq!(document.diagnostics.len(), 1, "{:?}", document.diagnostics);
    assert_eq!(document.diagnostics[0].code.to_string(), "ABE-PARSE-002");
    assert_eq!(document.diagnostics[0].severity, Severity::Warning);
}

#[test]
fn boundary_parse_does_not_treat_hscale_directive_as_participant() {
    // ABE-BUG-01 D3：生成物里的 `  hscale auto` 是声明行，不是参与者。
    // 判别回归可见性：若 `hscale` 被当成参与者，输入就被视为「有参与者」，
    // ABE-PARSE-002 告警便不会出现 —— 本用例用该告警钉住行类型判别。
    let document = parse_msc("msc\n  hscale auto\n---\n").expect("parse directive-only input");

    assert!(document.ast.is_empty(), "声明行不得产生 AST 节点");
    assert_eq!(document.diagnostics.len(), 1, "{:?}", document.diagnostics);
    assert_eq!(document.diagnostics[0].code.to_string(), "ABE-PARSE-002");
    assert!(
        document.diagnostics[0]
            .message
            .contains("neither participants"),
        "`hscale` 不得被登记为参与者：{}",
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
        "参与者声明必须按声明顺序进入 AST"
    );
    assert!(
        document.diagnostics.is_empty(),
        "参与者声明是合法输入，不应产生诊断：{:?}",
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

    assert_eq!(first, second, "同一产物重复解析必须得到相同 AST（确定性）");
}

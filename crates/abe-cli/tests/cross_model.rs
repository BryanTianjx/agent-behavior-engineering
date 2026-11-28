//! 跨模型验证测试（ABE-ENG-001 §12.3 步骤 12、§12.4 POC-003/004/005）。
//!
//! 覆盖三类人为注入的不一致：
//! - POC-003：MSC 缺失必需响应消息 → Cross-model 检测交互不完整
//! - POC-004：SDL 允许未授权状态转换 → Cross-model 检测违规路径
//! - POC-005：BPMN 活动未映射到 IR Action → 报告未映射节点和严重度
//!
//! 另含 CV-009：Runtime Contract 未覆盖 IR 状态 / 转换 / 禁止行为。

use std::path::{Path, PathBuf};

use abe_contract::RuntimeContract;
use abe_ir::CanonicalIrPackage;
use abe_model::ModelBackend;
use abe_validator::{
    CrossModelInput, CrossModelRule, CrossModelValidator, Cv002Rule, Cv003Rule, Cv004Rule,
    Cv009Rule,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn fixture(name: &str) -> PathBuf {
    repo_root().join("fixtures/cross-model").join(name)
}

fn load_ir(name: &str) -> CanonicalIrPackage {
    let raw = std::fs::read_to_string(fixture(name)).expect("fixture readable");
    CanonicalIrPackage::from_json(&raw).expect("fixture parses as canonical ir")
}

fn parse_msc(name: &str) -> abe_model::ModelAst {
    let raw = std::fs::read_to_string(fixture(name)).expect("fixture readable");
    let artifact = abe_model::ModelArtifact::new(
        abe_core::StableId::new("artifact:msc:test").unwrap(),
        abe_model::ModelArtifactKind::Msc,
        "msc",
        "0.1.0",
        raw,
        abe_core::Digest::of_str("test"),
        "0.1.0",
    );
    let backend = abe_backend_msc::MscBackend::new();
    let doc = backend
        .parse(&artifact, &abe_model::ParseOptions::default())
        .expect("msc parses");
    doc.ast
}

fn parse_sdl(name: &str) -> abe_model::ModelAst {
    let raw = std::fs::read_to_string(fixture(name)).expect("fixture readable");
    let artifact = abe_model::ModelArtifact::new(
        abe_core::StableId::new("artifact:sdl:test").unwrap(),
        abe_model::ModelArtifactKind::Sdl,
        "sdl",
        "0.1.0",
        raw,
        abe_core::Digest::of_str("test"),
        "0.1.0",
    );
    let backend = abe_backend_sdl::SdlBackend::new();
    let doc = backend
        .parse(&artifact, &abe_model::ParseOptions::default())
        .expect("sdl parses");
    doc.ast
}

fn parse_bpmn(name: &str) -> abe_model::ModelAst {
    let raw = std::fs::read_to_string(fixture(name)).expect("fixture readable");
    let artifact = abe_model::ModelArtifact::new(
        abe_core::StableId::new("artifact:bpmn:test").unwrap(),
        abe_model::ModelArtifactKind::Bpmn,
        "bpmn",
        "0.1.0",
        raw,
        abe_core::Digest::of_str("test"),
        "0.1.0",
    );
    let backend = abe_backend_bpmn::BpmnBackend::new();
    let doc = backend
        .parse(&artifact, &abe_model::ParseOptions::default())
        .expect("bpmn parses");
    doc.ast
}

#[test]
fn poc_003_missing_msc_response_is_detected() {
    let ir = load_ir("missing-msc-response.ir.json");
    let msc = parse_msc("missing-msc-response.msc");

    // 前置断言：该 MSC 确实缺少 READ_RESULT（IR 的 INT-001 要求它）
    assert!(
        !msc.messages.iter().any(|m| m.node.name == "READ_RESULT"),
        "fixture 必须真的缺少 READ_RESULT 消息"
    );
    assert!(
        msc.messages.iter().any(|m| m.node.name == "READ_REQUEST"),
        "fixture 必须保留 READ_REQUEST（只缺一条消息）"
    );

    let input = CrossModelInput {
        ir: &ir,
        msc: Some(&msc),
        sdl: None,
        bpmn: None,
        contract: None,
        evidence: &[],
        events: &[],
    };
    let report = Cv003Rule.check(&input);

    assert!(
        report.iter().any(|d| d.code.to_string() == "ABE-CROSS-003"),
        "必须检测到交互不完整，实际：{:?}",
        report
    );
    assert!(!report.is_empty());
    assert!(report.iter().all(|d| d.is_blocking()));
}

#[test]
fn poc_004_unauthorized_sdl_transition_is_detected() {
    let ir = load_ir("unauthorized-transition.ir.json");
    let sdl = parse_sdl("unauthorized-transition.sdl");

    // 前置断言：该 SDL 确实含有 IR 未授权的 CREATED -> SUCCEEDED
    assert!(
        sdl.transitions
            .iter()
            .any(|t| t.source_state.as_str() == "CREATED" && t.target_state.as_str() == "SUCCEEDED"),
        "fixture 必须真的含有未授权转换"
    );

    let input = CrossModelInput {
        ir: &ir,
        msc: None,
        sdl: Some(&sdl),
        bpmn: None,
        contract: None,
        evidence: &[],
        events: &[],
    };
    let report = Cv002Rule.check(&input);

    assert!(
        report.iter().any(|d| d.code.to_string() == "ABE-CROSS-002"),
        "必须检测到 SDL 允许未授权转换，实际：{:?}",
        report
    );
}

#[test]
fn poc_005_unmapped_bpmn_activity_is_detected_with_severity() {
    let ir = load_ir("unmapped-bpmn-activity.ir.json");
    let bpmn = parse_bpmn("unmapped-bpmn-activity.bpmn");

    // 前置断言：解析器确实读到了 abe:irElementRef 扩展
    let mapped = bpmn
        .messages
        .iter()
        .find(|m| m.node.name == "validate_request")
        .expect("validate_request activity parsed");
    assert!(
        mapped.node.ir_element_ref.is_some(),
        "解析器必须提取 abe:irElementRef 扩展"
    );

    // 未映射的活动
    let orphan = bpmn
        .messages
        .iter()
        .find(|m| m.node.name == "orphan_activity")
        .expect("orphan activity parsed");
    assert!(
        orphan.node.ir_element_ref.is_none(),
        "orphan_activity 不得有 IR 引用"
    );

    let input = CrossModelInput {
        ir: &ir,
        msc: None,
        sdl: None,
        bpmn: Some(&bpmn),
        contract: None,
        evidence: &[],
        events: &[],
    };
    let report = Cv002Rule.check(&input);

    let diagnostic = report
        .iter()
        .find(|d| d.code.to_string() == "ABE-CROSS-002")
        .expect("必须报告未映射的 BPMN 活动");
    assert!(diagnostic.is_blocking(), "未映射节点必须报告严重度");
    assert!(
        diagnostic.message.contains("orphan_activity"),
        "诊断必须指出未映射节点，实际：{}",
        diagnostic.message
    );
}

#[test]
fn cv_009_detects_contract_that_does_not_cover_ir() {
    let ir = load_ir("missing-msc-response.ir.json");
    // 构造一个不覆盖 IR 全部状态的空契约
    let contract = RuntimeContract {
        contract_id: abe_core::StableId::new("contract:partial").unwrap(),
        contract_version: abe_core::Version::new(0, 1, 0),
        source_ir_id: ir.package_id.clone(),
        source_ir_digest: ir.digest(),
        behavior_profile_id: "BP-01".to_string(),
        profile_version: abe_core::Version::new(0, 1, 0),
        runtime_compatibility: abe_contract::RuntimeCompatibility {
            runtime_id: "reference".to_string(),
            min_contract_version: abe_core::Version::new(0, 1, 0),
            max_contract_version: abe_core::Version::new(0, 1, 0),
            enforced_features: Vec::new(),
            declared_unenforced_features: Vec::new(),
        },
        allowed_states: Vec::new(),
        allowed_transitions: Vec::new(),
        allowed_actions: Vec::new(),
        action_constraints: Vec::new(),
        capability_requirements: Vec::new(),
        retry_and_timeout_policies: Vec::new(),
        evidence_requirements: Vec::new(),
        prohibited_behaviors: Vec::new(),
        mapping_manifest_ref: "generated/manifests/test.json".to_string(),
        validation_report_refs: Vec::new(),
    };

    let input = CrossModelInput {
        ir: &ir,
        msc: None,
        sdl: None,
        bpmn: None,
        contract: Some(&contract),
        evidence: &[],
        events: &[],
    };
    let report = Cv009Rule.check(&input);

    assert!(
        report.iter().any(|d| d.code.to_string() == "ABE-CROSS-009"),
        "必须检测到契约未覆盖 IR，实际：{:?}",
        report
    );
}

#[test]
fn cross_model_validator_reports_which_rules_ran() {
    let ir = load_ir("missing-msc-response.ir.json");
    let mut validator = CrossModelValidator::new();
    validator
        .register(Box::new(Cv002Rule))
        .register(Box::new(Cv003Rule))
        .register(Box::new(Cv004Rule))
        .register(Box::new(Cv009Rule));

    let input = CrossModelInput::new(&ir);
    let report = validator.validate(&input);

    assert_eq!(report.rules_evaluated.len(), 4);
    assert_eq!(report.rules_evaluated[0], "CV-002");
    assert_eq!(report.rules_evaluated[3], "CV-009");
}

#[test]
fn the_consistent_example_passes_cross_model_checks() {
    // 反向保证：合法样例在三个视图一致时不得产生 error 级诊断。
    let ir = load_ir("missing-msc-response.ir.json");
    // 该交互场景引用了 MSG-001 (READ_REQUEST) 与 MSG-002 (TOOL_RESULT)，
    // 因此「一致」的 MSC 视图必须包含这两条消息。
    let msc = abe_model::ModelAst {
        states: Vec::new(),
        transitions: Vec::new(),
        messages: vec![
            abe_model::InteractionNode {
                node: abe_model::ModelNode {
                    node_id: abe_core::StableId::new("message:READ_REQUEST").unwrap(),
                    kind: abe_model::ModelNodeKind::Message,
                    name: "READ_REQUEST".to_string(),
                    ir_element_ref: None,
                },
                sender: abe_core::StableId::new("agent").unwrap(),
                receiver: abe_core::StableId::new("tool").unwrap(),
            },
            abe_model::InteractionNode {
                node: abe_model::ModelNode {
                    node_id: abe_core::StableId::new("message:READ_RESULT").unwrap(),
                    kind: abe_model::ModelNodeKind::Message,
                    // IR 中该消息的名称是 READ_RESULT（不是 TOOL_RESULT）
                    name: "READ_RESULT".to_string(),
                    ir_element_ref: None,
                },
                sender: abe_core::StableId::new("tool").unwrap(),
                receiver: abe_core::StableId::new("agent").unwrap(),
            },
        ],
    };

    let input = CrossModelInput {
        ir: &ir,
        msc: Some(&msc),
        sdl: None,
        bpmn: None,
        contract: None,
        evidence: &[],
        events: &[],
    };
    let report = Cv003Rule.check(&input);

    assert!(
        !report.iter().any(|d| d.is_blocking()),
        "消息齐全时不得报告交互不完整，实际：{:?}",
        report
    );
}

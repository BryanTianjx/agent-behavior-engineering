//! 跨模型验证测试（ABE-ENG-001 §12.3 步骤 12、§12.4 POC-003/004/005）。
//!
//! 覆盖人为注入的不一致：
//! - POC-003：MSC 缺失必需响应消息 → Cross-model 检测交互不完整
//! - POC-004：SDL 允许未授权状态转换 → Cross-model 检测违规路径
//! - POC-005：BPMN 活动未映射到 IR Action → 报告未映射节点和严重度
//! - CV-009：Runtime Contract 未覆盖 IR 状态 / 转换 / 禁止行为
//!
//! 并覆盖 ABE-CV-01 补齐的六条规则（CV-001 / CV-005 / CV-006 / CV-007 /
//! CV-008 / CV-010）：每条规则都有负向 fixture（`fixtures/cross-model/`）
//! 与期望诊断（`fixtures/expected-diagnostics/`），以及正向用例证明
//! 模型一致时不产生 error 级诊断。
//!
//! 硬约束：跨模型规则只判定映射与覆盖，**不**把「模型生成成功」当作
//! 「模型验证通过」；缺证据时本套用例要求报告 error，而不是默认通过。

use std::path::{Path, PathBuf};

use abe_contract::RuntimeContract;
use abe_evidence::EvidenceEnvelope;
use abe_ir::CanonicalIrPackage;
use abe_model::ModelBackend;
use abe_validator::{
    CrossModelInput, CrossModelRule, CrossModelValidator, Cv001Rule, Cv002Rule, Cv003Rule,
    Cv004Rule, Cv005Rule, Cv006Rule, Cv007Rule, Cv008Rule, Cv009Rule, Cv010Rule, DecisionView,
    EventRef, PetriView, TlaView, UppaalView,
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

fn load_json<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let raw = std::fs::read_to_string(fixture(name)).expect("fixture readable");
    serde_json::from_str(&raw).expect("fixture parses")
}

fn load_text(name: &str) -> String {
    std::fs::read_to_string(fixture(name)).expect("fixture readable")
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

/// 运行事件与证据封装的 fixture 形态（与 conformance 层导出结构一致）。
#[derive(Debug, serde::Deserialize)]
struct RuntimeFixture {
    events: Vec<EventFixture>,
    evidence: Vec<EvidenceEnvelope>,
}

#[derive(Debug, serde::Deserialize)]
struct EventFixture {
    event_id: String,
    execution_id: String,
    #[serde(default)]
    behavior_element_refs: Vec<String>,
}

impl RuntimeFixture {
    fn event_refs(&self) -> Vec<EventRef<'_>> {
        self.events
            .iter()
            .map(|event| EventRef {
                event_id: &event.event_id,
                execution_id: &event.execution_id,
                behavior_element_refs: &event.behavior_element_refs,
            })
            .collect()
    }
}

/// 期望诊断描述（与 `crates/abe-validator/tests/fixture_matrix.rs` 同构）。
#[derive(Debug, serde::Deserialize)]
struct ExpectedDiagnostic {
    code: String,
    severity: String,
    category: String,
    #[serde(default)]
    element_refs: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct ExpectedFile {
    expected_diagnostics: Vec<ExpectedDiagnostic>,
}

fn load_expected(name: &str) -> Vec<ExpectedDiagnostic> {
    let path = repo_root().join("fixtures/expected-diagnostics").join(name);
    let raw = std::fs::read_to_string(&path).expect("expected diagnostics readable");
    let file: ExpectedFile = serde_json::from_str(&raw).expect("expected diagnostics parse");
    file.expected_diagnostics
}

/// 断言实际诊断包含每一条期望诊断（额外诊断允许，期望项缺失即失败）。
fn assert_expected(actual: &[abe_diagnostics::Diagnostic], expected: &[ExpectedDiagnostic]) {
    assert!(!expected.is_empty(), "期望诊断不得为空");
    for item in expected {
        assert!(
            !item.element_refs.is_empty(),
            "期望诊断 `{}` 必须声明元素定位",
            item.code
        );
        let found = actual.iter().any(|diagnostic| {
            diagnostic.code.to_string() == item.code
                && diagnostic.severity.as_str() == item.severity
                && diagnostic.category.as_str() == item.category
                && item
                    .element_refs
                    .iter()
                    .all(|reference| diagnostic.element_refs.contains(reference))
        });
        assert!(found, "未找到期望诊断 {item:?}，实际诊断：{actual:#?}");
    }
}

/// 断言每条诊断都带有元素定位（ABE-CV-01 验收标准 2）。
fn assert_all_located(diagnostics: &[abe_diagnostics::Diagnostic], context: &str) {
    assert!(
        !diagnostics.is_empty(),
        "{context}: 注入的不一致必须被检出（空报告不构成通过）"
    );
    for diagnostic in diagnostics {
        assert!(
            !diagnostic.element_refs.is_empty(),
            "{context}: 诊断 `{}` 缺少元素定位",
            diagnostic.code
        );
        assert!(
            diagnostic.is_blocking(),
            "{context}: 跨模型不一致必须是 error 级诊断"
        );
    }
}

fn all_rules() -> CrossModelValidator {
    let mut validator = CrossModelValidator::new();
    validator
        .register(Box::new(Cv001Rule))
        .register(Box::new(Cv002Rule))
        .register(Box::new(Cv003Rule))
        .register(Box::new(Cv004Rule))
        .register(Box::new(Cv005Rule))
        .register(Box::new(Cv006Rule))
        .register(Box::new(Cv007Rule))
        .register(Box::new(Cv008Rule))
        .register(Box::new(Cv009Rule))
        .register(Box::new(Cv010Rule));
    validator
}

// ------------------------------------------------------------------
// 既有规则：POC-003 / POC-004 / POC-005 / CV-009
// ------------------------------------------------------------------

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
        msc: Some(&msc),
        ..CrossModelInput::new(&ir)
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
        sdl: Some(&sdl),
        ..CrossModelInput::new(&ir)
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
        bpmn: Some(&bpmn),
        ..CrossModelInput::new(&ir)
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
        contract: Some(&contract),
        ..CrossModelInput::new(&ir)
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
fn cross_model_validator_evaluates_all_ten_rules() {
    let ir = load_ir("missing-msc-response.ir.json");
    let report = all_rules().validate(&CrossModelInput::new(&ir));

    let mut ids = report.rules_evaluated.clone();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 10, "全部 10 条 CV 规则都必须被评估：{ids:?}");
    for expected in [
        "CV-001", "CV-002", "CV-003", "CV-004", "CV-005", "CV-006", "CV-007", "CV-008", "CV-009",
        "CV-010",
    ] {
        assert!(
            ids.iter().any(|id| id == expected),
            "规则 {expected} 未出现在评估列表：{ids:?}"
        );
    }
}

// ------------------------------------------------------------------
// CV-001 HTN ↔ BPMN
// ------------------------------------------------------------------

#[test]
fn cv_001_detects_uncovered_and_undeclared_activities() {
    let ir = load_ir("cv001-htn-coverage.ir.json");
    let bpmn = parse_bpmn("cv001-htn-uncovered.bpmn");

    let input = CrossModelInput {
        bpmn: Some(&bpmn),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv001Rule.check(&input);

    assert_all_located(&diagnostics, "CV-001 负向");
    assert_eq!(
        diagnostics.len(),
        2,
        "应只报告「未覆盖」与「未声明」两处不一致，实际：{diagnostics:#?}"
    );
    assert_expected(&diagnostics, &load_expected("cv001-htn-uncovered.json"));
}

#[test]
fn cv_001_covered_decomposition_passes() {
    let ir = load_ir("cv001-htn-coverage.ir.json");
    let bpmn = parse_bpmn("cv001-htn-covered.bpmn");

    let input = CrossModelInput {
        bpmn: Some(&bpmn),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv001Rule.check(&input);

    assert!(
        diagnostics.is_empty(),
        "任务分解覆盖且未映射活动已声明时不得报错，实际：{diagnostics:#?}"
    );
}

// ------------------------------------------------------------------
// CV-005 SDL ↔ Petri Net
// ------------------------------------------------------------------

#[test]
fn cv_005_detects_concurrency_synchronisation_and_resource_conflicts() {
    let ir = load_ir("cv005-petri-conflict.ir.json");
    let net: PetriView = load_json("cv005-petri-conflict.petri.json");

    let input = CrossModelInput {
        petri: Some(&net),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv005Rule.check(&input);

    assert_all_located(&diagnostics, "CV-005 负向");
    assert_expected(&diagnostics, &load_expected("cv005-petri-conflict.json"));
}

#[test]
fn cv_005_projection_of_consistent_ir_passes() {
    let ir = load_ir("missing-msc-response.ir.json");
    let net: PetriView = load_json("cv005-petri-consistent.petri.json");

    // 前置断言：该 fixture 是 IR 的完整投影（每个状态一个位置）
    assert_eq!(net.places.len(), ir.states.len());
    assert!(net
        .places
        .iter()
        .all(|place| place.ir_element_ref.is_some()));

    let input = CrossModelInput {
        petri: Some(&net),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv005Rule.check(&input);

    assert!(
        diagnostics.is_empty(),
        "一致的 Petri 投影不得报错，实际：{diagnostics:#?}"
    );
}

// ------------------------------------------------------------------
// CV-006 IR ↔ DMN / Policy
// ------------------------------------------------------------------

#[test]
fn cv_006_detects_decisions_violating_constraints_and_authorisation() {
    let ir = load_ir("missing-msc-response.ir.json");
    let decision: DecisionView = load_json("cv006-policy-violations.dmn.json");

    let input = CrossModelInput {
        decision: Some(&decision),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv006Rule.check(&input);

    assert_all_located(&diagnostics, "CV-006 负向");
    assert_eq!(
        diagnostics.len(),
        4,
        "应报告约束违反、授权缺失、结果不可解释、动作不存在，实际：{diagnostics:#?}"
    );
    assert_expected(&diagnostics, &load_expected("cv006-policy-violations.json"));
}

#[test]
fn cv_006_consistent_policy_passes() {
    let ir = load_ir("missing-msc-response.ir.json");
    let decision: DecisionView = load_json("cv006-policy-consistent.dmn.json");

    let input = CrossModelInput {
        decision: Some(&decision),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv006Rule.check(&input);

    assert!(
        diagnostics.is_empty(),
        "决策表与约束一致时不得报错，实际：{diagnostics:#?}"
    );
}

// ------------------------------------------------------------------
// CV-007 IR ↔ TLA+
// ------------------------------------------------------------------

#[test]
fn cv_007_detects_stale_tla_module() {
    let ir = load_ir("cv007-stale-module.ir.json");
    let tla = TlaView {
        projection_id: "tla:pkg:cross-model-stale-tla".to_string(),
        module: load_text("cv007-stale-module.tla"),
    };

    let input = CrossModelInput {
        tla: Some(&tla),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv007Rule.check(&input);

    assert_all_located(&diagnostics, "CV-007 负向");
    assert_eq!(
        diagnostics.len(),
        4,
        "应报告摘要不同步、缺状态、缺动作、不变量不可追溯，实际：{diagnostics:#?}"
    );
    assert_expected(&diagnostics, &load_expected("cv007-stale-module.json"));
}

#[test]
fn cv_007_projection_of_current_ir_passes() {
    let ir = load_ir("missing-msc-response.ir.json");
    let projection = abe_formal_tla::project_to_tla(&ir, &[]);
    let tla = TlaView {
        projection_id: projection.projection_id.clone(),
        module: projection.module,
    };

    let input = CrossModelInput {
        tla: Some(&tla),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv007Rule.check(&input);

    assert!(
        diagnostics.is_empty(),
        "当前 IR 的 TLA+ 投影必须可追溯，实际：{diagnostics:#?}"
    );
}

// ------------------------------------------------------------------
// CV-008 IR ↔ UPPAAL
// ------------------------------------------------------------------

#[test]
fn cv_008_detects_timing_gaps() {
    let ir = load_ir("missing-msc-response.ir.json");
    let uppaal: UppaalView = load_json("cv008-timing-gaps.uppaal.json");

    let input = CrossModelInput {
        uppaal: Some(&uppaal),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv008Rule.check(&input);

    assert_all_located(&diagnostics, "CV-008 负向");
    assert_eq!(
        diagnostics.len(),
        3,
        "应报告时钟假设缺失、上界不一致、引用不存在，实际：{diagnostics:#?}"
    );
    assert_expected(&diagnostics, &load_expected("cv008-timing-gaps.json"));
}

#[test]
fn cv_008_detects_time_triggered_transition_without_clock() {
    let mut ir = load_ir("missing-msc-response.ir.json");
    ir.transitions.push(abe_ir::BehaviorTransition::new(
        abe_core::StableId::new("TR-TIMEOUT").unwrap(),
        abe_core::StableId::new("WAITING_TOOL").unwrap(),
        abe_core::StableId::new("FAILED").unwrap(),
        abe_ir::TransitionTrigger::Timeout,
    ));
    let uppaal: UppaalView = load_json("cv008-timing-consistent.uppaal.json");

    let input = CrossModelInput {
        uppaal: Some(&uppaal),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv008Rule.check(&input);

    assert_all_located(&diagnostics, "CV-008 时间触发转换");
    assert!(
        diagnostics.iter().any(|d| d
            .element_refs
            .contains(&"transition:TR-TIMEOUT".to_string())),
        "必须报告缺少时钟的时间触发转换，实际：{diagnostics:#?}"
    );
}

#[test]
fn cv_008_consistent_timing_passes() {
    let ir = load_ir("missing-msc-response.ir.json");
    let uppaal: UppaalView = load_json("cv008-timing-consistent.uppaal.json");

    let input = CrossModelInput {
        uppaal: Some(&uppaal),
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv008Rule.check(&input);

    assert!(
        diagnostics.is_empty(),
        "时间约束映射完整时不得报错，实际：{diagnostics:#?}"
    );
}

// ------------------------------------------------------------------
// CV-010 Runtime ↔ Evidence
// ------------------------------------------------------------------

#[test]
fn cv_010_detects_evidence_gaps() {
    let ir = load_ir("missing-msc-response.ir.json");
    let runtime: RuntimeFixture = load_json("cv010-evidence-gaps.runtime.json");
    let events = runtime.event_refs();

    let input = CrossModelInput {
        evidence: &runtime.evidence,
        events: &events,
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv010Rule.check(&input);

    assert_all_located(&diagnostics, "CV-010 负向");
    assert_eq!(
        diagnostics.len(),
        4,
        "应报告事件断链与三条必需证据不可接受，实际：{diagnostics:#?}"
    );
    assert_expected(&diagnostics, &load_expected("cv010-evidence-gaps.json"));
}

#[test]
fn cv_010_consistent_evidence_passes() {
    let ir = load_ir("missing-msc-response.ir.json");
    let runtime: RuntimeFixture = load_json("cv010-evidence-consistent.runtime.json");
    let events = runtime.event_refs();

    let input = CrossModelInput {
        evidence: &runtime.evidence,
        events: &events,
        ..CrossModelInput::new(&ir)
    };
    let diagnostics = Cv010Rule.check(&input);

    assert!(
        diagnostics.is_empty(),
        "证据来源、完整性、可信级别与事件关联齐备时不得报错，实际：{diagnostics:#?}"
    );
}

#[test]
fn cv_010_missing_evidence_is_never_reported_as_success() {
    let ir = load_ir("missing-msc-response.ir.json");
    let input = CrossModelInput::new(&ir);

    let diagnostics = Cv010Rule.check(&input);

    assert_all_located(&diagnostics, "CV-010 缺证据");
    assert_eq!(
        diagnostics.len(),
        ir.evidence_requirements.len(),
        "每条必需证据缺失都必须单独报告，实际：{diagnostics:#?}"
    );
}

// ------------------------------------------------------------------
// 正向总闸：模型一致时无 error 级诊断
// ------------------------------------------------------------------

#[test]
fn the_consistent_example_passes_cross_model_checks() {
    // 反向保证：合法样例在全部视图一致时不得产生 error 级诊断。
    let ir = load_ir("missing-msc-response.ir.json");
    // 该交互场景引用了 MSG-001 (READ_REQUEST) 与 MSG-002 (TOOL_RESULT)，
    // 因此「一致」的 MSC 视图必须包含这两条消息。
    let msc = abe_model::ModelAst {
        states: Vec::new(),
        transitions: Vec::new(),
        participants: Vec::new(),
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

    let petri: PetriView = load_json("cv005-petri-consistent.petri.json");
    let decision: DecisionView = load_json("cv006-policy-consistent.dmn.json");
    let uppaal: UppaalView = load_json("cv008-timing-consistent.uppaal.json");
    let runtime: RuntimeFixture = load_json("cv010-evidence-consistent.runtime.json");
    let events = runtime.event_refs();
    let projection = abe_formal_tla::project_to_tla(&ir, &[]);
    let tla = TlaView {
        projection_id: projection.projection_id.clone(),
        module: projection.module,
    };

    let input = CrossModelInput {
        msc: Some(&msc),
        evidence: &runtime.evidence,
        events: &events,
        petri: Some(&petri),
        decision: Some(&decision),
        tla: Some(&tla),
        uppaal: Some(&uppaal),
        ..CrossModelInput::new(&ir)
    };
    let report = all_rules().validate(&input);

    assert!(
        report.passed(),
        "模型一致时不得产生 error 级诊断，实际：{:#?}",
        report.diagnostics
    );
    assert_eq!(report.rules_evaluated.len(), 10);
}

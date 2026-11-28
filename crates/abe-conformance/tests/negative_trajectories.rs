//! 负向轨迹验收测试（ABE-ENG-001 §14）。
//!
//! 覆盖 Conformance 闭环的负向面，每个 fixture 对应 `fixtures/conformance/<name>/`，
//! 期望诊断在 `fixtures/expected-diagnostics/<name>.json`（与 fixture 同名）。
//!
//! 每个场景都必须命中「四态中的某一具体态」，且**不得**为 `CONFORMANT`：
//! - 事件乱序（`ABE-CONF-013`）→ `PARTIAL`
//! - 事件缺失（`ABE-CONF-014`）→ `PARTIAL`
//! - 时钟偏差（`ABE-CONF-015`）→ `PARTIAL`
//! - 证据伪造 · 摘要不符（`ABE-CONF-016`）→ `NON_CONFORMANT`
//! - 证据伪造 · 信任越级（`ABE-CONF-017`）→ `NON_CONFORMANT`

use std::path::{Path, PathBuf};

use abe_conformance::{ConformanceEngine, ConformanceReport, ConformanceStatus, PayloadRepository};
use abe_contract::RuntimeContract;
use abe_core::Severity;
use abe_evidence::{EvidenceEnvelope, EvidenceType, ProducerKind, TrustLevel};

/// 负向场景清单：(fixture 目录名, 负向类别)。
const SCENARIOS: &[(&str, &str)] = &[
    ("out-of-order-events", "out-of-order"),
    ("missing-events", "missing"),
    ("clock-skew", "clock-skew"),
    ("forged-digest", "evidence-forgery"),
    ("trust-escalation", "evidence-forgery"),
];

/// §14 要求的四类负向场景，缺一不可。
const REQUIRED_CATEGORIES: &[&str] = &["out-of-order", "missing", "clock-skew", "evidence-forgery"];

const CONTRACT_JSON: &str =
    include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn contract() -> RuntimeContract {
    serde_json::from_str(CONTRACT_JSON).expect("the shipped contract parses")
}

fn fixture_dir(name: &str) -> PathBuf {
    repo_root().join("fixtures/conformance").join(name)
}

fn expected_path(name: &str) -> PathBuf {
    repo_root()
        .join("fixtures/expected-diagnostics")
        .join(format!("{name}.json"))
}

fn load_events(name: &str) -> Vec<abe_conformance::RuntimeEvent> {
    let raw = std::fs::read_to_string(fixture_dir(name).join("events.json"))
        .unwrap_or_else(|e| panic!("{name}: events.json readable: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: events.json parses: {e}"))
}

fn load_evidence(name: &str) -> Vec<EvidenceEnvelope> {
    let raw = std::fs::read_to_string(fixture_dir(name).join("evidence.json"))
        .unwrap_or_else(|e| panic!("{name}: evidence.json readable: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: evidence.json parses: {e}"))
}

/// 正向轨迹（`examples/tool-agent/fixtures/success`）——用作「声明越级」的诚实基线。
fn success_fixture(file: &str) -> PathBuf {
    repo_root()
        .join("examples/tool-agent/fixtures/success")
        .join(file)
}

fn load_success_events() -> Vec<abe_conformance::RuntimeEvent> {
    let raw = std::fs::read_to_string(success_fixture("events.json"))
        .expect("success: events.json readable");
    serde_json::from_str(&raw).expect("success: events.json parses")
}

fn load_success_evidence() -> Vec<EvidenceEnvelope> {
    let raw = std::fs::read_to_string(success_fixture("evidence.json"))
        .expect("success: evidence.json readable");
    serde_json::from_str(&raw).expect("success: evidence.json parses")
}

/// 定位成功轨迹中的工具结果证据（`producer_kind = tool`）。
fn tool_evidence_index(evidence: &[EvidenceEnvelope]) -> usize {
    evidence
        .iter()
        .position(|envelope| envelope.producer_kind == ProducerKind::Tool)
        .expect("成功轨迹必须包含工具结果证据")
}

/// 期望诊断文件（与 fixture 同名）。
#[derive(Debug, serde::Deserialize)]
struct ExpectedFile {
    fixture: String,
    #[serde(default)]
    description: String,
    expected_status: String,
    expected_diagnostics: Vec<ExpectedDiagnostic>,
}

#[derive(Debug, serde::Deserialize)]
struct ExpectedDiagnostic {
    code: String,
    severity: String,
    category: String,
    #[serde(default)]
    element_refs: Vec<String>,
}

fn load_expected(name: &str) -> ExpectedFile {
    let path = expected_path(name);
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{name}: missing expected-diagnostics file {}: {e}",
            path.display()
        )
    });
    let expected: ExpectedFile =
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: expectation parses: {e}"));
    assert_eq!(
        expected.fixture, name,
        "{name}: expectation must describe its own fixture"
    );
    assert!(
        !expected.expected_diagnostics.is_empty(),
        "{name}: 期望诊断不得为空"
    );
    expected
}

/// 以 fixture 目录为根解析 `payload_ref` 的证据载荷仓库。
struct FixturePayloads {
    root: PathBuf,
}

impl FixturePayloads {
    fn new(name: &str) -> Self {
        Self {
            root: fixture_dir(name),
        }
    }
}

impl PayloadRepository for FixturePayloads {
    fn payload(&self, payload_ref: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(payload_ref)).ok()
    }
}

/// 固定载荷仓库：用于「同一 fixture + 诚实载荷」的正向对照。
struct FixedPayloads {
    entries: Vec<(String, Vec<u8>)>,
}

impl PayloadRepository for FixedPayloads {
    fn payload(&self, payload_ref: &str) -> Option<Vec<u8>> {
        self.entries
            .iter()
            .find(|(key, _)| key == payload_ref)
            .map(|(_, value)| value.clone())
    }
}

fn run(name: &str, engine: &ConformanceEngine, with_payloads: bool) -> ConformanceReport {
    let contract = contract();
    let events = load_events(name);
    let evidence = load_evidence(name);
    if with_payloads {
        let payloads = FixturePayloads::new(name);
        engine.check_with_payloads(&contract, &events, &evidence, &payloads)
    } else {
        engine.check(&contract, &events, &evidence)
    }
}

fn serialized(status: ConformanceStatus) -> String {
    serde_json::to_value(status)
        .expect("ConformanceStatus serialises")
        .as_str()
        .expect("ConformanceStatus serialises to a string")
        .to_string()
}

fn assert_diagnostics(report: &ConformanceReport, expected: &ExpectedFile, name: &str) {
    for want in &expected.expected_diagnostics {
        let found = report.diagnostics.iter().any(|diagnostic| {
            diagnostic.code.to_string() == want.code
                && diagnostic.severity.as_str() == want.severity
                && diagnostic.category.as_str() == want.category
                && want
                    .element_refs
                    .iter()
                    .all(|reference| diagnostic.element_refs.contains(reference))
        });
        assert!(
            found,
            "{name}: 未产生期望诊断 {} {} {}（实际产生：{:?}）",
            want.code,
            want.severity,
            want.category,
            report
                .diagnostics
                .iter()
                .map(|diagnostic| (
                    diagnostic.code.to_string(),
                    diagnostic.severity.as_str(),
                    diagnostic.category.as_str(),
                    diagnostic.element_refs.clone()
                ))
                .collect::<Vec<_>>()
        );
    }

    for want in &expected.expected_diagnostics {
        assert_eq!(
            want.severity, "error",
            "{name}: 负向场景的诊断必须是 error 级（{} 声明为 {}）",
            want.code, want.severity
        );
        assert!(
            report.diagnostics.iter().any(|diagnostic| {
                diagnostic.code.to_string() == want.code && diagnostic.severity == Severity::Error
            }),
            "{name}: {} 必须以 error 级 severity 出现",
            want.code
        );
    }
}

/// AC1：每份 fixture 都有同名期望诊断，且期望内容与实际诊断一致。
#[test]
fn every_conformance_fixture_matches_its_expected_diagnostics() {
    let categories: Vec<&str> = SCENARIOS.iter().map(|(_, category)| *category).collect();
    for required in REQUIRED_CATEGORIES {
        assert!(
            categories.contains(required),
            "§14 要求的负向类别 `{required}` 缺少 fixture"
        );
    }

    let dir = repo_root().join("fixtures/conformance");
    let mut discovered: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("fixtures/conformance exists: {e}"))
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    discovered.sort();
    let mut declared: Vec<String> = SCENARIOS
        .iter()
        .map(|(name, _)| (*name).to_string())
        .collect();
    declared.sort();
    assert_eq!(
        discovered, declared,
        "fixtures/conformance 下的目录必须与测试清单一一对应（新增 fixture 需登记期望诊断）"
    );

    for (name, _) in SCENARIOS {
        let expected = load_expected(name);
        let with_payloads = matches!(*name, "forged-digest");
        let report = run(name, &ConformanceEngine::new(), with_payloads);

        assert_eq!(
            serialized(report.status),
            expected.expected_status,
            "{name}: 结论与期望不一致（{}）",
            expected.description
        );
        assert_ne!(
            report.status,
            ConformanceStatus::Conforming,
            "{name}: 负向场景不得判定为 CONFORMANT"
        );
        assert_diagnostics(&report, &expected, name);
    }
}

/// AC2：事件乱序 → 具体态 `PARTIAL`（不是 CONFORMANT）。
#[test]
fn out_of_order_events_are_partial_not_conformant() {
    let report = run("out-of-order-events", &ConformanceEngine::new(), false);
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert!(report.violations.is_empty(), "乱序本身不是行为违规");
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-013"
            && diagnostic.severity == Severity::Error));
}

/// AC2：事件缺失 → 具体态 `PARTIAL`（不是 CONFORMANT）。
#[test]
fn missing_events_are_partial_not_conformant() {
    let report = run("missing-events", &ConformanceEngine::new(), false);
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert!(report.violations.is_empty(), "缺事件不是行为违规");
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-014"
            && diagnostic.severity == Severity::Error));
}

/// AC2：时钟偏差 → 具体态 `PARTIAL`（不是 CONFORMANT）。
#[test]
fn clock_skew_is_partial_not_conformant() {
    let report = run("clock-skew", &ConformanceEngine::new(), false);
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-015"
            && diagnostic.severity == Severity::Error));
}

/// AC3：integrity_digest 不符 → 诊断 + `NON_CONFORMANT`。
#[test]
fn forged_digest_is_detected_as_non_conformant() {
    let report = run("forged-digest", &ConformanceEngine::new(), true);
    assert_eq!(report.status, ConformanceStatus::NonConforming);
    assert!(
        !report.violations.is_empty(),
        "证据伪造必须记录为违规（非仅告警）"
    );
    assert!(
        report.violations.iter().any(|violation| violation
            .element_refs
            .iter()
            .any(|reference| reference == "evidence:ev-tool-1")),
        "违规必须指向被改写的证据"
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-016"
            && diagnostic.severity == Severity::Error));
}

/// AC3：trust_level 越级 → 诊断 + `NON_CONFORMANT`。
#[test]
fn trust_escalation_is_detected_as_non_conformant() {
    let report = run("trust-escalation", &ConformanceEngine::new(), false);
    assert_eq!(report.status, ConformanceStatus::NonConforming);
    assert!(!report.violations.is_empty());
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-017"
            && diagnostic.severity == Severity::Error));
}

/// AC3（本卡）：Runtime / Tool 产出的证据声明高于策略值时，仍须被 `ABE-CONF-017` 检出。
///
/// 这正是参考 Runtime 修复前的写法：把 `tool_result` 直接写成
/// `trust_level = externally_confirmed`（策略值只有 `self_reported`）。
#[test]
fn tool_result_claiming_more_than_its_policy_value_is_detected() {
    let mut evidence = load_success_evidence();
    let index = tool_evidence_index(&evidence);
    let evidence_id = evidence[index].evidence_id.to_string();
    let policy_value = abe_evidence::TrustPolicy::evaluate(
        evidence[index].producer_kind,
        evidence[index].evidence_type,
        evidence[index].verification_status,
    );
    assert_eq!(
        policy_value,
        TrustLevel::SelfReported,
        "Tool + tool_result 的策略值必须是 self_reported"
    );

    // 旧参考 Runtime 的自证：比策略值高两级
    evidence[index].trust_level = TrustLevel::ExternallyConfirmed;

    let report = ConformanceEngine::new().check(&contract(), &load_success_events(), &evidence);
    assert_eq!(
        report.status,
        ConformanceStatus::NonConforming,
        "自证升级必须记为违规，实际诊断：{:?}",
        report.diagnostics
    );
    assert!(
        report.violations.iter().any(|violation| violation
            .element_refs
            .iter()
            .any(|reference| *reference == format!("evidence:{evidence_id}"))),
        "违规必须指向越级的证据 `{evidence_id}`"
    );
    let diagnostic = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-017")
        .expect("必须产生 ABE-CONF-017");
    assert_eq!(diagnostic.severity, Severity::Error);
    assert!(
        diagnostic
            .element_refs
            .contains(&format!("evidence:{evidence_id}")),
        "诊断必须指向越级的证据"
    );
}

/// 有条件放宽：工具**代理**外部确认（`evidence_type = external_confirmation`）时，
/// 声明 `externally_confirmed` 不算越级（不误报）。
///
/// 但它不能冒充工具结果：`EV-TOOLRESULT`（`evidence_type = tool_result`）
/// 仍然缺证，结论只能是 `PARTIAL`。
#[test]
fn tool_relayed_external_confirmation_is_not_flagged_as_escalation() {
    let mut evidence = load_success_evidence();
    let index = tool_evidence_index(&evidence);
    evidence[index].evidence_type = EvidenceType::ExternalConfirmation;
    evidence[index].trust_level = TrustLevel::ExternallyConfirmed;

    let report = ConformanceEngine::new().check(&contract(), &load_success_events(), &evidence);
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-017"),
        "工具转呈外部确认不得被判为越级，实际诊断：{:?}",
        report.diagnostics
    );
    assert!(report.violations.is_empty());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-010"),
        "缺少 tool_result 证据时必须报 ABE-CONF-010"
    );
    assert_eq!(report.status, ConformanceStatus::Partial);
}

/// 反向保证：摘要检测不是「一律报错」—— 载荷与声明一致时不得产生伪造诊断。
#[test]
fn matching_payload_produces_no_forgery_diagnostic() {
    let name = "forged-digest";
    let root = fixture_dir(name);
    let payloads = FixedPayloads {
        entries: vec![
            (
                "payload/capability.json".to_string(),
                std::fs::read(root.join("payload/capability.json")).expect("payload readable"),
            ),
            (
                "payload/acceptance.json".to_string(),
                std::fs::read(root.join("payload/acceptance.json")).expect("payload readable"),
            ),
            (
                // ev-tool-1 声明的摘要覆盖的正是这份内容
                "payload/tool-result.json".to_string(),
                b"{\"action\":\"dispatch_read_tool\",\"result\":\"tampered\"}\n".to_vec(),
            ),
        ],
    };
    let report = ConformanceEngine::new().check_with_payloads(
        &contract(),
        &load_events(name),
        &load_evidence(name),
        &payloads,
    );
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-016"),
        "载荷与摘要一致时不得报伪造，实际诊断：{:?}",
        report.diagnostics
    );
    assert_eq!(report.status, ConformanceStatus::Conforming);
    assert!(report.violations.is_empty());
}

/// 时钟偏差容差可配置：放宽到偏差之上即不再报 ABE-CONF-015。
#[test]
fn clock_skew_tolerance_is_configurable() {
    let engine = ConformanceEngine::new().with_clock_skew_tolerance_seconds(4_000);
    assert_eq!(engine.clock_skew_tolerance_seconds(), 4_000);
    let report = run("clock-skew", &engine, false);
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-015"),
        "容差放宽后不得再报时钟偏差"
    );
    assert_eq!(report.status, ConformanceStatus::Conforming);
}

/// 缺载荷时不得声称完整性已校验（assurance_note 必须标注该限制）。
#[test]
fn absence_of_payload_repository_is_disclosed() {
    let report = run("out-of-order-events", &ConformanceEngine::new(), false);
    let note = report.assurance_note.expect("assurance note is present");
    assert!(
        note.contains("NOT re-verified"),
        "未提供载荷仓库时必须披露 integrity_digest 未重算，实际：{note}"
    );
}

/// 时间戳不可解析时不得当作「时间一致」：
/// 事件侧 → `ABE-CONF-013`（无法建立时间序），证据侧 → `ABE-CONF-015`（无法建立时间基）。
#[test]
fn unparsable_timestamps_cannot_establish_a_time_base() {
    let mut events = load_events("clock-skew");
    events[0].observed_at = "2026-11-28 10:00:00".to_string();
    let report = ConformanceEngine::new().check(&contract(), &events, &load_evidence("clock-skew"));
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-013"
            && diagnostic.severity == Severity::Error));

    let mut evidence = load_evidence("clock-skew");
    let tool_evidence = evidence
        .iter_mut()
        .find(|envelope| envelope.tool_call_id.is_some())
        .expect("the clock-skew fixture has tool-call evidence");
    tool_evidence.observed_at = "not-a-timestamp".to_string();
    let report = ConformanceEngine::new().check(&contract(), &load_events("clock-skew"), &evidence);
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-015"
            && diagnostic.severity == Severity::Error));
}

/// 本卡 AC2：`agent + tool_result + self_reported` **不得**满足 `EV-TOOLRESULT`。
///
/// Agent 的策略上界正是 `self_reported`，所以这种冒名样本不会触发 `ABE-CONF-017`
/// —— 只要判定不看 `producer_kind`，它就能静默填满一条工具产物要求。
/// 绑定生产者之后，它必须被 `ABE-CONF-010` 拦下，结论降为 `PARTIAL`。
#[test]
fn agent_self_reported_tool_result_cannot_impersonate_the_bound_producer() {
    let mut evidence = load_success_evidence();
    let index = tool_evidence_index(&evidence);
    // 用一份「策略上界内」的 Agent 自述替换工具产物
    evidence[index].producer = "compromised-agent".to_string();
    evidence[index].producer_kind = ProducerKind::Agent;
    evidence[index].source_ref = "agent://self-report".to_string();
    evidence[index].trust_level = TrustLevel::SelfReported;
    assert_eq!(evidence[index].evidence_type, EvidenceType::ToolResult);

    let report = ConformanceEngine::new().check(&contract(), &load_success_events(), &evidence);

    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "冒名样本不得让结论变为 CONFORMANT，实际诊断：{:?}",
        report.diagnostics
    );
    assert!(
        report.violations.is_empty(),
        "冒名面是证据绑定问题，不是行为违规：{:?}",
        report.violations
    );
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-017"),
        "Agent 自述在策略上界内，不应报越级：{:?}",
        report.diagnostics
    );
    let diagnostic = report
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code.to_string() == "ABE-CONF-010"
                && diagnostic
                    .element_refs
                    .iter()
                    .any(|reference| reference == "evidence:EV-TOOLRESULT")
        })
        .unwrap_or_else(|| {
            panic!(
                "缺少指向 EV-TOOLRESULT 的 ABE-CONF-010，实际诊断：{:?}",
                report.diagnostics
            )
        });
    assert_eq!(diagnostic.severity, Severity::Error);
    assert!(
        diagnostic.message.contains("producer_kind"),
        "诊断必须说明缺的是 `producer_kind` 维度，实际：{}",
        diagnostic.message
    );
}

/// 本卡 AC2：`runtime + tool_result + runtime_observed` 同样不得满足 `EV-TOOLRESULT`。
///
/// Runtime 观测级证据高于要求的 `self_reported` 下界，只看类型 + 等级时它也会
/// 通过；但「Runtime 产出的 tool_result」根本不是工具产物，绑定后必须被拒。
#[test]
fn runtime_observation_cannot_impersonate_the_bound_tool_result() {
    let mut evidence = load_success_evidence();
    let index = tool_evidence_index(&evidence);
    evidence[index].producer = "reference-runtime".to_string();
    evidence[index].producer_kind = ProducerKind::Runtime;
    evidence[index].source_ref = "runtime://exec-1".to_string();
    evidence[index].trust_level = TrustLevel::RuntimeObserved;

    let report = ConformanceEngine::new().check(&contract(), &load_success_events(), &evidence);

    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "Runtime 冒名工具产物不得让结论变为 CONFORMANT，实际诊断：{:?}",
        report.diagnostics
    );
    assert!(!report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-017"));
    let diagnostic = report
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code.to_string() == "ABE-CONF-010"
                && diagnostic
                    .element_refs
                    .iter()
                    .any(|reference| reference == "evidence:EV-TOOLRESULT")
        })
        .unwrap_or_else(|| {
            panic!(
                "缺少指向 EV-TOOLRESULT 的 ABE-CONF-010，实际诊断：{:?}",
                report.diagnostics
            )
        });
    assert!(diagnostic.message.contains("producer_kind"));
}

/// 同一生产者类别、但来自别的来源的工具产物也不得满足 `EV-TOOLRESULT`
/// （「别的来源」冒名面）。
#[test]
fn tool_result_from_another_source_does_not_satisfy_the_requirement() {
    let mut evidence = load_success_evidence();
    let index = tool_evidence_index(&evidence);
    evidence[index].producer = "other-tool".to_string();
    evidence[index].source_ref = "tool://other/result".to_string();
    assert_eq!(evidence[index].producer_kind, ProducerKind::Tool);

    let report = ConformanceEngine::new().check(&contract(), &load_success_events(), &evidence);

    assert_eq!(report.status, ConformanceStatus::Partial);
    let diagnostic = report
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code.to_string() == "ABE-CONF-010"
                && diagnostic
                    .element_refs
                    .iter()
                    .any(|reference| reference == "evidence:EV-TOOLRESULT")
        })
        .unwrap_or_else(|| {
            panic!(
                "缺少指向 EV-TOOLRESULT 的 ABE-CONF-010，实际诊断：{:?}",
                report.diagnostics
            )
        });
    assert!(
        diagnostic.message.contains("`source`"),
        "诊断必须说明缺的是 `source` 维度，实际：{}",
        diagnostic.message
    );
}

/// 要求自身未绑定 `producer_kind` 时按「不可满足」处理（fail-closed），
/// 并在诊断里点名缺失的维度。
#[test]
fn requirement_without_a_producer_binding_is_unsatisfiable() {
    let mut contract = contract();
    let requirement = contract
        .evidence_requirements
        .iter_mut()
        .find(|requirement| requirement.evidence_requirement_id.as_str() == "EV-TOOLRESULT")
        .expect("the shipped contract binds EV-TOOLRESULT");
    requirement.producer_kind = None;

    let report =
        ConformanceEngine::new().check(&contract, &load_success_events(), &load_success_evidence());

    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "未绑定生产者的要求不可被任何证据满足，实际诊断：{:?}",
        report.diagnostics
    );
    let diagnostic = report
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code.to_string() == "ABE-CONF-010"
                && diagnostic
                    .element_refs
                    .iter()
                    .any(|reference| reference == "evidence:EV-TOOLRESULT")
        })
        .unwrap_or_else(|| {
            panic!(
                "缺少指向 EV-TOOLRESULT 的 ABE-CONF-010，实际诊断：{:?}",
                report.diagnostics
            )
        });
    assert!(
        diagnostic.message.contains("producer_kind")
            && diagnostic.message.contains("unsatisfiable"),
        "诊断必须说明要求侧缺 `producer_kind` 绑定，实际：{}",
        diagnostic.message
    );
}

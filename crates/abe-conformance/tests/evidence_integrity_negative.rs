//! Evidence integrity negative acceptance tests (TD-007).
//!
//! 四类篡改：篡改/删除/截断/重排，各 ≥3 例，逐条断言**具体诊断码**
//!（不再只断言 `!= CONFORMANT`）。所有用例均在“诚实基线”上做负向变异：
//! 基线 = 签名后证据 + 与载荷摘要一致的载荷仓库 = `Conforming` + 0 违规 +
//! 唯一 `ABE-CONF-025`（ provenance 链未闭合，警告级，不降级）。
//!
//! 实测诊断码（诚实基线）：
//!   空摘要        → Partial, ABE-EVID-001 + ABE-CONF-023
//!   摘要畸形      → Partial, ABE-EVID-002 + ABE-CONF-023
//!   摘要不符      → NonConforming, ABE-EVID-004 + ABE-CONF-023 (+ PayloadIntegrity 违规)
//!   trust 提权    → NonConforming, ABE-CONF-017 (+ TrustEscalation 违规)
//!   删 ev-tool-1  → Partial, ABE-CONF-010 (EV-TOOLRESULT)
//!   删 ev-cap-1   → Conforming, 仅 ABE-CONF-025  —— 检测边界，如实登记
//!   删 ev-accept-1→ Conforming, 仅 ABE-CONF-025  —— 检测边界，如实登记
//!   载荷全不可用  → Partial, ABE-CONF-016 ×3
//!   载荷缺 1 个   → Partial, ABE-CONF-016 ×1
//!   载荷缺 2 个   → Partial, ABE-CONF-016 ×2
//!   事件全量倒序  → Partial, ABE-CONF-013 ×6 + ABE-CONF-014 ×4
//!   事件相邻交换  → Partial, ABE-CONF-013 + ABE-CONF-014
//!   事件非相邻交换→ Partial, ABE-CONF-013 + ABE-CONF-014
//!
//! 陷阱（已规避）：
//!   * ReplayGuard：每个用例内部通过 `trust::verifier_arc()` 新建 Verifier，
//!     绝不跨用例复用同一实例。
//!   * 载荷仓库根：`payload_ref` 形如 `payload/capability.json`，根必须是
//!     `fixtures/conformance/forged-digest`（篡改载荷）或
//!     `.../digest-matching-payload`（诚实载荷），而非 `.../payload`。
//!
//! 详见 `evidence/evidence-trust/` 中的检测边界登记（TD-007/A3）。

#![forbid(unsafe_code)]

use std::path::PathBuf;

use abe_conformance::{
    ConformanceEngine, ConformanceReport, ConformanceStatus, EvidenceIntegrityStatus,
    PayloadRepository, ViolationKind,
};
use abe_core::{Digest, Severity};
use abe_evidence::{EvidenceEnvelope, TrustLevel};

#[path = "../src/test_support.rs"]
mod trust;
use abe_contract::RuntimeContract;

const CONTRACT_JSON: &str =
    include_str!("./../../../examples/tool-agent/generated/tool-agent.contract.json");

const FIXTURE: &str = "forged-digest";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn fixture_dir() -> PathBuf {
    repo_root().join("fixtures/conformance").join(FIXTURE)
}

fn honest_payload_root() -> PathBuf {
    fixture_dir().join("digest-matching-payload")
}

fn contract() -> RuntimeContract {
    serde_json::from_str(CONTRACT_JSON).expect("the shipped contract parses")
}

fn load_events() -> Vec<abe_conformance::RuntimeEvent> {
    let raw = std::fs::read_to_string(fixture_dir().join("events.json"))
        .unwrap_or_else(|e| panic!("{FIXTURE}: events.json readable: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{FIXTURE}: events.json parses: {e}"))
}

fn load_evidence() -> Vec<EvidenceEnvelope> {
    let raw = std::fs::read_to_string(fixture_dir().join("evidence.json"))
        .unwrap_or_else(|e| panic!("{FIXTURE}: evidence.json readable: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{FIXTURE}: evidence.json parses: {e}"))
}

/// 以全新 Verifier 签名并运行检查（避免 ReplayGuard 跨用例判重放）。
fn run_signed(
    evidence: &[EvidenceEnvelope],
    payloads: &impl PayloadRepository,
) -> ConformanceReport {
    let mut evidence = evidence.to_vec();
    trust::sign_and_verify(&mut evidence);
    ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check_with_payloads(&contract(), &load_events(), &evidence, payloads)
}

/// 诚实载荷仓库：根为 `digest-matching-payload/`，每条 `payload_ref` 均能解析
/// 且与声明的 `integrity_digest` 一致。
fn honest_payloads() -> abe_conformance::payload::DirectoryPayloadRepository {
    abe_conformance::payload::DirectoryPayloadRepository::new(honest_payload_root())
}

/// 载荷不可用：空仓库，所有 `payload_ref` 解析为 `None`。
fn unavailable_payloads() -> abe_conformance::payload::InlinePayloadRepository {
    abe_conformance::payload::InlinePayloadRepository::new()
}

/// 载荷部分不可用：仅保留给定的 `payload_ref`，其余视为不可用。
fn partial_payloads(kept: &[&str]) -> abe_conformance::payload::InlinePayloadRepository {
    let mut repo = abe_conformance::payload::InlinePayloadRepository::new();
    for ref_ in kept {
        let path = honest_payload_root().join(ref_);
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{ref_}: payload readable: {e}"));
        repo.insert(ref_.to_string(), bytes);
    }
    repo
}

/// 报告中出现的全部诊断码。
fn codes(report: &ConformanceReport) -> Vec<String> {
    report
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect()
}

/// 报告中出现的全部错误级诊断码。
fn error_codes(report: &ConformanceReport) -> Vec<String> {
    report
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| diagnostic.code.to_string())
        .collect()
}

/// 断言报告包含给定诊断码（至少一次）。
fn assert_has_code(report: &ConformanceReport, code: &str) {
    assert!(
        codes(report).iter().any(|c| c == code),
        "expected diagnostic {code} to be produced, actual codes: {:?}",
        codes(report)
    );
}

/// 断言错误级诊断码集合（忽略 ABE-CONF-025  provenance 警告）与给定集合相等，
/// 不关心顺序。
fn assert_error_codes_eq(report: &ConformanceReport, expected: &[&str]) {
    let mut actual: Vec<String> = error_codes(report)
        .iter()
        .filter(|c| c.as_str() != "ABE-CONF-025")
        .cloned()
        .collect();
    let mut expected: Vec<String> = expected.iter().map(|c| (*c).to_string()).collect();
    actual.sort();
    expected.sort();
    assert_eq!(
        actual, expected,
        "error diagnostics mismatch (CONF-025 provenance warning excluded), actual: {:?}",
        actual
    );
}

/// 断言给定诊断码出现的次数。
fn assert_code_count(report: &ConformanceReport, code: &str, count: usize) {
    let got = codes(report).iter().filter(|c| c.as_str() == code).count();
    assert_eq!(
        got,
        count,
        "expected {count} occurrences of {code}, actual codes: {:?}",
        codes(report)
    );
}

/// 诚实基线：签名后证据 + 与载荷摘要一致的载荷仓库。
#[test]
fn honest_baseline_is_conforming_without_violation() {
    let report = run_signed(&load_evidence(), &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::Conforming);
    assert_eq!(report.violations, Vec::<abe_conformance::Violation>::new());
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Verified
    );
    assert_error_codes_eq(&report, &[]);
    // provenance 链未闭合只以警告披露，不降级
    assert_has_code(&report, "ABE-CONF-025");
}

// ---------------------------------------------------------------------------
// 篡改（tamper）：对载荷完整性或 trust 等级的改写
// ---------------------------------------------------------------------------

/// 空摘要：`integrity_digest` 为空字符串，签名可成立（签名覆盖摘要字段本身），
/// 但完整性校验走 `MissingDigest` → `ABE-EVID-001`；消费者校验因无可校验摘要
/// 也拒绝建立信任 → `ABE-CONF-023`。不推入 `PayloadIntegrity` 违规，故为
/// `Partial` 而非 `NonConforming` —— 这是检测边界之一。
#[test]
fn empty_integrity_digest_is_rejected() {
    let mut evidence = load_evidence();
    let idx = evidence
        .iter()
        .position(|envelope| envelope.evidence_id.as_str() == "ev-tool-1")
        .expect("ev-tool-1 present");
    evidence[idx].integrity_digest = Digest::from_raw("");
    let report = run_signed(&evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Failed
    );
    assert!(report.violations.is_empty());
    assert_error_codes_eq(&report, &["ABE-EVID-001", "ABE-CONF-023"]);
}

/// 摘要畸形：非 64 位小写十六进制 → `ABE-EVID-002` + `ABE-CONF-023`，`Partial`。
#[test]
fn malformed_integrity_digest_is_rejected() {
    let mut evidence = load_evidence();
    let idx = evidence
        .iter()
        .position(|envelope| envelope.evidence_id.as_str() == "ev-tool-1")
        .expect("ev-tool-1 present");
    evidence[idx].integrity_digest = Digest::from_raw("not-a-valid-digest");
    let report = run_signed(&evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Failed
    );
    assert!(report.violations.is_empty());
    assert_error_codes_eq(&report, &["ABE-EVID-002", "ABE-CONF-023"]);
}

/// 摘要不符：声明摘要与载荷重算摘要不一致 → `ABE-EVID-004` + `ABE-CONF-023`，
/// 推入 `PayloadIntegrity` 违规，故为 `NonConforming`。
#[test]
fn digest_mismatch_is_rejected() {
    let mut evidence = load_evidence();
    let idx = evidence
        .iter()
        .position(|envelope| envelope.evidence_id.as_str() == "ev-tool-1")
        .expect("ev-tool-1 present");
    evidence[idx].integrity_digest =
        Digest::of_str("0000000000000000000000000000000000000000000000000000000000000000");
    let report = run_signed(&evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::NonConforming);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Failed
    );
    assert_eq!(
        report.violations.len(),
        1,
        "expect exactly one PayloadIntegrity violation, actual: {:?}",
        report.violations
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.kind == ViolationKind::PayloadIntegrity),
        "expect a PayloadIntegrity violation, actual: {:?}",
        report.violations
    );
    assert_error_codes_eq(&report, &["ABE-EVID-004", "ABE-CONF-023"]);
}

/// Trust 等级提权：`ev-cap-1` 声明 `externally_confirmed` 高于消费者建立的
/// `runtime_observed` 上限 → `ABE-CONF-017` + `TrustEscalation` 违规，
/// `NonConforming`。
#[test]
fn trust_level_escalation_is_rejected() {
    let mut evidence = load_evidence();
    let idx = evidence
        .iter()
        .position(|envelope| envelope.evidence_id.as_str() == "ev-cap-1")
        .expect("ev-cap-1 present");
    evidence[idx].trust_level = TrustLevel::ExternallyConfirmed;
    let report = run_signed(&evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::NonConforming);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Verified
    );
    assert_eq!(
        report.violations.len(),
        1,
        "expect exactly one TrustEscalation violation, actual: {:?}",
        report.violations
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.kind == ViolationKind::TrustEscalation),
        "expect a TrustEscalation violation, actual: {:?}",
        report.violations
    );
    assert_error_codes_eq(&report, &["ABE-CONF-017"]);
}

// ---------------------------------------------------------------------------
// 删除（delete）：丢失某条证据，看强制性证据需求是否仍能被满足
// ---------------------------------------------------------------------------

/// 删除 `ev-tool-1`：强制性需求 `EV-TOOLRESULT` 无法被满足（也无其它
/// `tool_result` 证据）→ `ABE-CONF-010` 指向 `evidence:EV-TOOLRESULT`，
/// `Partial`。
#[test]
fn delete_ev_tool_1_is_rejected() {
    let mut evidence = load_evidence();
    evidence.retain(|envelope| envelope.evidence_id.as_str() != "ev-tool-1");
    let report = run_signed(&evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Verified
    );
    assert!(report.violations.is_empty());
    assert_error_codes_eq(&report, &["ABE-CONF-010"]);
    assert_has_code(&report, "ABE-CONF-025");
}

/// 删除 `ev-cap-1`：**检测边界**。其余两条证据（ev-tool-1、ev-accept-1）均能
/// 被消费者验证，且 `ev-accept-1` 同样能满足 `EV-CAP`/`EV-ACCEPT` 的
/// runtime_observation 绑定，故强制性需求全部仍可满足，判定为
/// `Conforming` —— 引擎**不**把 ev-cap-1 的缺失视为不符。此边界须如实登记，
/// 不得以“改判定语义”掩盖。
#[test]
fn delete_ev_cap_1_is_conforming_detection_boundary() {
    let mut evidence = load_evidence();
    evidence.retain(|envelope| envelope.evidence_id.as_str() != "ev-cap-1");
    let report = run_signed(&evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::Conforming);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Verified
    );
    assert!(report.violations.is_empty());
    assert_error_codes_eq(&report, &[]);
    assert_has_code(&report, "ABE-CONF-025");
}

/// 删除 `ev-accept-1`：**检测边界**。同理，`ev-cap-1` 仍能满足
/// `EV-CAP`/`EV-ACCEPT`，判定为 `Conforming`。
#[test]
fn delete_ev_accept_1_is_conforming_detection_boundary() {
    let mut evidence = load_evidence();
    evidence.retain(|envelope| envelope.evidence_id.as_str() != "ev-accept-1");
    let report = run_signed(&evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::Conforming);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Verified
    );
    assert!(report.violations.is_empty());
    assert_error_codes_eq(&report, &[]);
    assert_has_code(&report, "ABE-CONF-025");
}

// ---------------------------------------------------------------------------
// 截断（truncate）：载荷不可用，完整性无法重算
// ---------------------------------------------------------------------------

/// 载荷全部不可用（空仓库）：三条证据的 `payload_ref` 均解析为 `None`，
/// 各产一条 `ABE-CONF-016`，`integrity = Failed`，`Partial`。
#[test]
fn all_payloads_unavailable_are_rejected() {
    let evidence = load_evidence();
    let report = run_signed(&evidence, &unavailable_payloads());
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Failed
    );
    assert!(report.violations.is_empty());
    assert_code_count(&report, "ABE-CONF-016", 3);
}

/// 载荷缺 1 个（`payload/tool-result.json` 不提供）：仅 `ev-tool-1` 的
/// 完整性无法重算 → 1 条 `ABE-CONF-016`，`Partial`。
#[test]
fn one_payload_unavailable_is_rejected() {
    let evidence = load_evidence();
    let report = run_signed(
        &evidence,
        &partial_payloads(&["payload/capability.json", "payload/acceptance.json"]),
    );
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Failed
    );
    assert!(report.violations.is_empty());
    assert_code_count(&report, "ABE-CONF-016", 1);
}

/// 载荷缺 2 个（仅保留 `payload/capability.json`）：`ev-tool-1` 与
/// `ev-accept-1` 的完整性无法重算 → 2 条 `ABE-CONF-016`，`Partial`。
#[test]
fn two_payloads_unavailable_are_rejected() {
    let evidence = load_evidence();
    let report = run_signed(&evidence, &partial_payloads(&["payload/capability.json"]));
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Failed
    );
    assert!(report.violations.is_empty());
    assert_code_count(&report, "ABE-CONF-016", 2);
}

// ---------------------------------------------------------------------------
// 重排（reorder）：事件记录顺序与观测时间戳矛盾，时序无法建立
// ---------------------------------------------------------------------------

/// 事件全量倒序：每对相邻事件均出现“记录在后但观测更早” → `ABE-CONF-013` ×6，
/// 且各事件的 `source_state` 从未被到达 → `ABE-CONF-014` ×4，`Partial`。
#[test]
fn events_fully_reversed_are_rejected() {
    let mut events = load_events();
    events.reverse();
    let mut evidence = load_evidence();
    trust::sign_and_verify(&mut evidence);
    let report = ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check_with_payloads(&contract(), &events, &evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert_eq!(
        report.evidence_integrity_status,
        EvidenceIntegrityStatus::Verified
    );
    assert!(report.violations.is_empty());
    assert_code_count(&report, "ABE-CONF-013", 6);
    assert_code_count(&report, "ABE-CONF-014", 4);
}

/// 事件相邻交换（e1<->e2）：产生 1 条 `ABE-CONF-013`（顺序矛盾）和 1 条
/// `ABE-CONF-014`（e2 的 source_state READY 未被到达），`Partial`。
#[test]
fn events_adjacent_swap_is_rejected() {
    let mut events = load_events();
    let pos1 = events
        .iter()
        .position(|e| e.event_id.as_str() == "e1")
        .expect("e1 present");
    let pos2 = events
        .iter()
        .position(|e| e.event_id.as_str() == "e2")
        .expect("e2 present");
    events.swap(pos1, pos2);
    let mut evidence = load_evidence();
    trust::sign_and_verify(&mut evidence);
    let report = ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check_with_payloads(&contract(), &events, &evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert_code_count(&report, "ABE-CONF-013", 1);
    assert_code_count(&report, "ABE-CONF-014", 1);
}

/// 事件非相邻交换（e2<->e6）：同样破坏时序，产生 2 条
/// `ABE-CONF-013` 与 2 条 `ABE-CONF-014`，`Partial`。
#[test]
fn events_non_adjacent_swap_is_rejected() {
    let mut events = load_events();
    let pos2 = events
        .iter()
        .position(|e| e.event_id.as_str() == "e2")
        .expect("e2 present");
    let pos6 = events
        .iter()
        .position(|e| e.event_id.as_str() == "e6")
        .expect("e6 present");
    events.swap(pos2, pos6);
    let mut evidence = load_evidence();
    trust::sign_and_verify(&mut evidence);
    let report = ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check_with_payloads(&contract(), &events, &evidence, &honest_payloads());
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert_code_count(&report, "ABE-CONF-013", 2);
    assert_code_count(&report, "ABE-CONF-014", 2);
}

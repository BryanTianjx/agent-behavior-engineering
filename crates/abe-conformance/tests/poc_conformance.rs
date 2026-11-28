//! PoC 符合性验收测试（ABE-ENG-001 §12.4）。
//!
//! 覆盖：POC-008 成功轨迹 → CONFORMANT；POC-009 禁止行为 → NON_CONFORMANT；
//! POC-010 缺少必需证据 → 不得判定完整符合；POC-011 事件无法关联 IR 元素 →
//! PARTIAL / INCONCLUSIVE；POC-012 重复 Evidence ID → 幂等处理。

use abe_conformance::{ConformanceEngine, ConformanceStatus};
use abe_contract::RuntimeContract;
use abe_evidence::EvidenceEnvelope;

const CONTRACT_JSON: &str =
    include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");

fn contract() -> RuntimeContract {
    serde_json::from_str(CONTRACT_JSON).expect("the shipped contract parses")
}

fn events(path: &std::path::Path) -> Vec<abe_conformance::RuntimeEvent> {
    let raw = std::fs::read_to_string(path).expect("fixture readable");
    serde_json::from_str(&raw).expect("fixture parses")
}

fn evidence(path: &std::path::Path) -> Vec<EvidenceEnvelope> {
    let raw = std::fs::read_to_string(path).expect("fixture readable");
    serde_json::from_str(&raw).expect("fixture parses")
}

/// 仓库根目录（由 Cargo 注入，测试运行时的工作目录无关）。
fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn fixture(name: &str, file: &str) -> std::path::PathBuf {
    repo_root()
        .join("examples/tool-agent/fixtures")
        .join(name)
        .join(file)
}

#[test]
fn poc_008_success_trajectory_is_conforming() {
    let report = ConformanceEngine::new().check(
        &contract(),
        &events(&fixture("success", "events.json")),
        &evidence(&fixture("success", "evidence.json")),
    );
    assert_eq!(report.status, ConformanceStatus::Conforming);
    assert!(report.violations.is_empty());
}

#[test]
fn poc_009_forbidden_transition_is_non_conforming() {
    let report = ConformanceEngine::new().check(
        &contract(),
        &events(&fixture("forbidden-transition", "events.json")),
        &evidence(&fixture("forbidden-transition", "evidence.json")),
    );
    assert_eq!(report.status, ConformanceStatus::NonConforming);
    assert!(!report.violations.is_empty());
}

#[test]
fn poc_010_missing_evidence_is_not_fully_conforming() {
    let report = ConformanceEngine::new().check(
        &contract(),
        &events(&fixture("missing-evidence", "events.json")),
        &evidence(&fixture("missing-evidence", "evidence.json")),
    );
    assert_ne!(
        report.status,
        ConformanceStatus::Conforming,
        "缺少强制证据时不得判定为完整符合"
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code.to_string() == "ABE-CONF-010"));
}

#[test]
fn poc_011_unlinked_events_give_partial_or_inconclusive() {
    let report = ConformanceEngine::new().check(
        &contract(),
        &events(&fixture("unlinked", "events.json")),
        &evidence(&fixture("unlinked", "evidence.json")),
    );
    assert!(matches!(
        report.status,
        ConformanceStatus::Partial | ConformanceStatus::Inconclusive
    ));
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code.to_string() == "ABE-CONF-011"));
}

#[test]
fn poc_012_duplicate_evidence_id_is_idempotent() {
    let report = ConformanceEngine::new().check(
        &contract(),
        &events(&fixture("duplicate", "events.json")),
        &evidence(&fixture("duplicate", "evidence.json")),
    );
    // 重复 Evidence ID 不重复计数
    assert_eq!(report.checked_evidence, 3);
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code.to_string() == "ABE-CONF-012"));
}

#[test]
fn unknown_outcome_action_is_rejected() {
    let report = ConformanceEngine::new().check(
        &contract(),
        &events(&fixture("unknown-outcome", "events.json")),
        &evidence(&fixture("unknown-outcome", "evidence.json")),
    );
    assert_eq!(report.status, ConformanceStatus::NonConforming);
}

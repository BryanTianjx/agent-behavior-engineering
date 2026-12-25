//! PoC conformance acceptance tests (ABE-ENG-001 §12.4).
//!
//! Covers: POC-008 successful trajectory → CONFORMANT (with payloads); POC-009 forbidden behavior → NON_CONFORMANT;
//! POC-010 missing mandatory evidence → must not be judged fully conformant; POC-011 event cannot be linked to an IR element →
//! PARTIAL / INCONCLUSIVE; POC-012 duplicate Evidence ID → idempotent handling.
//! Additionally covers: Issue #8 four-state precedence (CONFORMANT > NON_CONFORMANT > PARTIAL > INCONCLUSIVE)
//! and regression: NOT_EVALUATED integrity must never be reported as CONFORMANT.

use abe_conformance::{ConformanceEngine, ConformanceStatus, InlinePayloadRepository};

#[path = "../src/test_support.rs"]
mod trust;
use abe_contract::RuntimeContract;
use abe_core::{Digest, StableId};
use abe_evidence::{EvidenceEnvelope, EvidenceType, ProducerKind, TrustLevel};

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

/// The repository root (injected by Cargo; independent of the working directory at test runtime).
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
    // No payloads supplied => evidence_integrity_status = NOT_EVALUATED => status = Partial (F01).
    // The trajectory itself is conforming (no violations); integrity was simply not re-verified.
    assert_eq!(report.status, ConformanceStatus::Partial);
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
        "when mandatory evidence is missing, it must not be judged fully conformant"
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
    // Duplicate Evidence IDs are not counted twice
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

/// POC-008 with payloads: successful trajectory with all payloads supplied → CONFORMANT.
/// Without payloads (poc_008) the integrity is NOT_EVALUATED → Partial; with payloads
/// that match the declared digests → CONFORMANT.
#[test]
fn poc_013_success_with_payloads_is_conforming() {
    // Payload bytes whose SHA-256 digests we will declare in the envelopes.
    let capability_payload = br#"{"capability":"tool.read","scope":"read-only"}"#;
    let tool_result_payload = br#"{"action":"dispatch_read_tool","result":"ok"}"#;
    let acceptance_payload = br#"{"acceptance":"met"}"#;

    let mut repository = InlinePayloadRepository::new();
    repository.insert("evidence/capability.json", capability_payload);
    repository.insert("evidence/tool-result.json", tool_result_payload);
    repository.insert("evidence/acceptance.json", acceptance_payload);

    // Build envelopes whose integrity_digest matches the payload bytes exactly.
    let capability_digest = Digest::of_bytes(capability_payload);
    let tool_result_digest = Digest::of_bytes(tool_result_payload);
    let acceptance_digest = Digest::of_bytes(acceptance_payload);

    let mut ev_cap = EvidenceEnvelope::new(
        StableId::new("ev-cap-1").expect("valid id"),
        EvidenceType::RuntimeObservation,
        "reference-runtime",
        ProducerKind::Runtime,
        StableId::new("exec-1").expect("valid id"),
        "2026-11-28T10:00:01Z",
        "exec-1",
        "runtime://exec-1/capability",
        capability_digest,
    );
    ev_cap.trust_level = TrustLevel::RuntimeObserved;
    ev_cap.payload_ref = "evidence/capability.json".to_string();

    let mut ev_tool = EvidenceEnvelope::new(
        StableId::new("ev-tool-1").expect("valid id"),
        EvidenceType::ToolResult,
        "read-only-tool",
        ProducerKind::Tool,
        StableId::new("exec-1").expect("valid id"),
        "2026-11-28T10:00:04Z",
        "tc-1",
        "tool://read-only/result",
        tool_result_digest,
    );
    ev_tool.trust_level = TrustLevel::SelfReported;
    ev_tool.payload_ref = "evidence/tool-result.json".to_string();

    let mut ev_accept = EvidenceEnvelope::new(
        StableId::new("ev-accept-1").expect("valid id"),
        EvidenceType::RuntimeObservation,
        "reference-runtime",
        ProducerKind::Runtime,
        StableId::new("exec-1").expect("valid id"),
        "2026-11-28T10:00:06Z",
        "exec-1",
        "runtime://exec-1/acceptance",
        acceptance_digest,
    );
    ev_accept.trust_level = TrustLevel::RuntimeObserved;
    ev_accept.payload_ref = "evidence/acceptance.json".to_string();

    let mut evidence = vec![ev_cap, ev_tool, ev_accept];
    let _receipts = trust::sign_and_verify(&mut evidence);
    let report = ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check_with_payloads(
            &contract(),
            &events(&fixture("success", "events.json")),
            &evidence,
            &repository,
        );
    assert_eq!(
        report.status,
        ConformanceStatus::Conforming,
        "actual diagnostics: {:?}",
        report.diagnostics
    );
    assert!(report.violations.is_empty());
    assert_eq!(
        report.evidence_integrity_status,
        abe_conformance::EvidenceIntegrityStatus::Verified
    );
}

/// INCONCLUSIVE: empty event stream → no observations, no verdict.
#[test]
fn poc_014_empty_event_stream_is_inconclusive() {
    let report = ConformanceEngine::new().check(&contract(), &[], &[]);
    assert_eq!(
        report.status,
        ConformanceStatus::Inconclusive,
        "actual diagnostics: {:?}",
        report.diagnostics
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code.to_string() == "ABE-CONF-019"));
}

/// Issue #8: four-state precedence decision table.
/// Violations (forgery/tampering) win over partial/incomplete; integrity failure
/// (payload unavailable) yields Partial; missing/conflicting evidence yields Partial;
/// empty observation yields Inconclusive; clean trajectory yields Conforming.
#[test]
fn poc_015_four_state_precedence_table() {
    // 1. NON_CONFORMANT: tampered payload → violation → NonConforming (regardless of completeness)
    let mut repo = InlinePayloadRepository::new();
    repo.insert("evidence/tool-result.json", b"{\"tampered\":true}");
    let report = ConformanceEngine::new().check_with_payloads(
        &contract(),
        &events(&fixture("success", "events.json")),
        &evidence(&fixture("success", "evidence.json")),
        &repo,
    );
    assert_eq!(
        report.status,
        ConformanceStatus::NonConforming,
        "tampered payload must be NonConforming, actual: {:?}",
        report.diagnostics
    );

    // 2. PARTIAL: success trajectory without payloads → integrity NotEvaluated → Partial
    let report = ConformanceEngine::new().check(
        &contract(),
        &events(&fixture("success", "events.json")),
        &evidence(&fixture("success", "evidence.json")),
    );
    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "no payloads must be Partial, actual: {:?}",
        report.diagnostics
    );

    // 3. PARTIAL: missing mandatory evidence → Partial (not Conforming)
    let report = ConformanceEngine::new().check(
        &contract(),
        &events(&fixture("missing-evidence", "events.json")),
        &evidence(&fixture("missing-evidence", "evidence.json")),
    );
    assert_ne!(
        report.status,
        ConformanceStatus::Conforming,
        "missing evidence must not be Conforming, actual: {:?}",
        report.diagnostics
    );

    // 4. INCONCLUSIVE: empty event stream → no observations
    let report = ConformanceEngine::new().check(&contract(), &[], &[]);
    assert_eq!(
        report.status,
        ConformanceStatus::Inconclusive,
        "empty stream must be Inconclusive, actual: {:?}",
        report.diagnostics
    );

    // 5. CONFORMANT: clean trajectory with matching payloads
    // Build envelopes whose integrity_digest matches the payload bytes exactly.
    let capability_payload = br#"{"capability":"tool.read","scope":"read-only"}"#;
    let tool_result_payload = br#"{"action":"dispatch_read_tool","result":"ok"}"#;
    let acceptance_payload = br#"{"acceptance":"met"}"#;

    let mut repo = InlinePayloadRepository::new();
    repo.insert("evidence/capability.json", capability_payload);
    repo.insert("evidence/tool-result.json", tool_result_payload);
    repo.insert("evidence/acceptance.json", acceptance_payload);

    let capability_digest = Digest::of_bytes(capability_payload);
    let tool_result_digest = Digest::of_bytes(tool_result_payload);
    let acceptance_digest = Digest::of_bytes(acceptance_payload);

    let mut ev_cap = EvidenceEnvelope::new(
        StableId::new("ev-cap-1").expect("valid id"),
        EvidenceType::RuntimeObservation,
        "reference-runtime",
        ProducerKind::Runtime,
        StableId::new("exec-1").expect("valid id"),
        "2026-11-28T10:00:01Z",
        "exec-1",
        "runtime://exec-1/capability",
        capability_digest,
    );
    ev_cap.trust_level = TrustLevel::RuntimeObserved;
    ev_cap.payload_ref = "evidence/capability.json".to_string();

    let mut ev_tool = EvidenceEnvelope::new(
        StableId::new("ev-tool-1").expect("valid id"),
        EvidenceType::ToolResult,
        "read-only-tool",
        ProducerKind::Tool,
        StableId::new("exec-1").expect("valid id"),
        "2026-11-28T10:00:04Z",
        "tc-1",
        "tool://read-only/result",
        tool_result_digest,
    );
    ev_tool.trust_level = TrustLevel::SelfReported;
    ev_tool.payload_ref = "evidence/tool-result.json".to_string();

    let mut ev_accept = EvidenceEnvelope::new(
        StableId::new("ev-accept-1").expect("valid id"),
        EvidenceType::RuntimeObservation,
        "reference-runtime",
        ProducerKind::Runtime,
        StableId::new("exec-1").expect("valid id"),
        "2026-11-28T10:00:06Z",
        "exec-1",
        "runtime://exec-1/acceptance",
        acceptance_digest,
    );
    ev_accept.trust_level = TrustLevel::RuntimeObserved;
    ev_accept.payload_ref = "evidence/acceptance.json".to_string();

    let mut evidence = vec![ev_cap, ev_tool, ev_accept];
    let _receipts = trust::sign_and_verify(&mut evidence);
    let report = ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check_with_payloads(
            &contract(),
            &events(&fixture("success", "events.json")),
            &evidence,
            &repo,
        );
    assert_eq!(
        report.status,
        ConformanceStatus::Conforming,
        "clean trajectory with payloads must be Conforming, actual: {:?}",
        report.diagnostics
    );
    assert!(report.violations.is_empty());
}

/// Regression: NOT_EVALUATED integrity (no payload repository) must never be
/// reported as CONFORMANT — even when the trajectory itself has no violations.
#[test]
fn poc_016_not_evaluated_cannot_become_conforming() {
    let report = ConformanceEngine::new().check(
        &contract(),
        &events(&fixture("success", "events.json")),
        &evidence(&fixture("success", "evidence.json")),
    );
    // Trajectory has no violations, but without payloads integrity is NOT_EVALUATED.
    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "no payloads must be Partial (not Conforming), actual: {:?}",
        report.diagnostics
    );
    assert_eq!(
        report.evidence_integrity_status,
        abe_conformance::EvidenceIntegrityStatus::NotEvaluated
    );
    // The assurance note must disclose non-recomputation.
    let note = report.assurance_note.as_deref().unwrap_or_default();
    assert!(
        note.contains("NOT re-verified"),
        "assurance note must disclose non-recomputation, actual note: {:?}",
        note
    );
}

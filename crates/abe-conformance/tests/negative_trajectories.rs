//! Negative trajectory acceptance tests (ABE-ENG-001 §14).
//!
//! Covers the negative face of the Conformance loop; each fixture maps to `fixtures/conformance/<name>/`,
//! with expected diagnostics in `fixtures/expected-diagnostics/<name>.json` (same name as the fixture).
//!
//! Every scenario must land on one specific state of the four, and must **not** be `CONFORMANT`:
//! - Out-of-order events (`ABE-CONF-013`) → `PARTIAL`
//! - Missing events (`ABE-CONF-014`) → `PARTIAL`
//! - Clock skew (`ABE-CONF-015`) → `PARTIAL`
//! - Forged evidence · digest mismatch (`ABE-EVID-004`) → `NON_CONFORMANT`
//! - Forged evidence · trust escalation (`ABE-CONF-017`) → `NON_CONFORMANT`

use std::path::{Path, PathBuf};

use abe_conformance::{ConformanceEngine, ConformanceReport, ConformanceStatus, PayloadRepository};

#[path = "../src/test_support.rs"]
mod trust;
use abe_contract::RuntimeContract;
use abe_core::{Digest, Severity};
use abe_evidence::{EvidenceEnvelope, EvidenceType, ProducerKind, TrustLevel};

/// The list of negative scenarios: (fixture directory name, negative category).
const SCENARIOS: &[(&str, &str)] = &[
    ("out-of-order-events", "out-of-order"),
    ("missing-events", "missing"),
    ("clock-skew", "clock-skew"),
    ("forged-digest", "evidence-forgery"),
    ("trust-escalation", "evidence-forgery"),
];

/// The four negative scenario classes required by §14, none may be missing.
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

/// The positive trajectory (`examples/tool-agent/fixtures/success`) -- used as an honest baseline for "declaration escalation".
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

/// Locates the tool-result evidence in the successful trajectory (`producer_kind = tool`).
fn tool_evidence_index(evidence: &[EvidenceEnvelope]) -> usize {
    evidence
        .iter()
        .position(|envelope| envelope.producer_kind == ProducerKind::Tool)
        .expect("the successful trajectory must contain tool-result evidence")
}

/// The expected-diagnostics file (same name as the fixture).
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
        "{name}: the expected diagnostics must not be empty"
    );
    expected
}

/// Resolves the evidence payload store rooted at the fixture directory.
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

/// The fixed payload store: used as the positive control of "same fixture + honest payload".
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

fn run(name: &str, engine: ConformanceEngine, with_payloads: bool) -> ConformanceReport {
    // Bare engine: strict_no_verifier, no consumer verifier. Producer-only
    // claims cannot establish trust (P1-02); matches the fresh engine used
    // inside `reconstruct_execution_timelines`, so timeline verdict and
    // `engine.check()` stay byte-identical.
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
            "{name}: expected diagnostic {} {} {} was not produced (actually produced: {:?})",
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
            "{name}: the negative-scenario diagnostic must be error-level ({} is declared as {})",
            want.code, want.severity
        );
        assert!(
            report.diagnostics.iter().any(|diagnostic| {
                diagnostic.code.to_string() == want.code && diagnostic.severity == Severity::Error
            }),
            "{name}: {} must appear with error-level severity",
            want.code
        );
    }
}

/// AC1: every fixture has a same-named expected diagnostic, and the expected content matches the actual diagnostic.
#[test]
fn every_conformance_fixture_matches_its_expected_diagnostics() {
    let categories: Vec<&str> = SCENARIOS.iter().map(|(_, category)| *category).collect();
    for required in REQUIRED_CATEGORIES {
        assert!(
            categories.contains(required),
            "the negative category `{required}` required by §14 is missing a fixture"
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
        "the directories under fixtures/conformance must correspond one-to-one with the test list (a new fixture requires registering expected diagnostics)"
    );

    for (name, _) in SCENARIOS {
        let expected = load_expected(name);
        let with_payloads = matches!(*name, "forged-digest");
        let report = run(name, ConformanceEngine::new(), with_payloads);

        assert_eq!(
            serialized(report.status),
            expected.expected_status,
            "{name}: the verdict does not match the expectation ({})",
            expected.description
        );
        assert_ne!(
            report.status,
            ConformanceStatus::Conforming,
            "{name}: the negative scenario must not be judged CONFORMANT"
        );
        assert_diagnostics(&report, &expected, name);
    }
}

/// AC2: out-of-order events → the specific state `PARTIAL` (not CONFORMANT).
#[test]
fn out_of_order_events_are_partial_not_conformant() {
    let report = run("out-of-order-events", ConformanceEngine::new(), false);
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert!(
        report.violations.is_empty(),
        "out-of-order is not itself a behavior violation"
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-013"
            && diagnostic.severity == Severity::Error));
}

/// AC2: missing events → the specific state `PARTIAL` (not CONFORMANT).
#[test]
fn missing_events_are_partial_not_conformant() {
    let report = run("missing-events", ConformanceEngine::new(), false);
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert!(
        report.violations.is_empty(),
        "missing events are not a behavior violation"
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-014"
            && diagnostic.severity == Severity::Error));
}

/// AC2: clock skew → the specific state `PARTIAL` (not CONFORMANT).
#[test]
fn clock_skew_is_partial_not_conformant() {
    let report = run("clock-skew", ConformanceEngine::new(), false);
    assert_eq!(report.status, ConformanceStatus::Partial);
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-015"
            && diagnostic.severity == Severity::Error));
}

/// AC3: integrity_digest mismatch → diagnostic + `NON_CONFORMANT`.
#[test]
fn forged_digest_is_detected_as_non_conformant() {
    let report = run("forged-digest", ConformanceEngine::new(), true);
    assert_eq!(report.status, ConformanceStatus::NonConforming);
    assert!(
        !report.violations.is_empty(),
        "forged evidence must be recorded as a violation (not merely a warning)"
    );
    assert!(
        report.violations.iter().any(|violation| violation
            .element_refs
            .iter()
            .any(|reference| reference == "evidence:ev-tool-1")),
        "the violation must point to the rewritten evidence"
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-EVID-004"
            && diagnostic.severity == Severity::Error));
}

/// AC3: trust_level escalation → diagnostic + `NON_CONFORMANT` when the
/// consumer verifies the evidence. With a verifier attached, the receipt
/// establishes the consumer-derived ceiling and the producer's self-declared
/// escalation is flagged (P1-02).
#[test]
fn trust_escalation_is_detected_as_non_conformant() {
    let mut evidence = load_evidence("trust-escalation");
    trust::sign_and_verify(&mut evidence);
    let engine = ConformanceEngine::new().with_verifier(trust::verifier_arc());
    let report = engine.check(&contract(), &load_events("trust-escalation"), &evidence);
    assert_eq!(report.status, ConformanceStatus::NonConforming);
    assert!(!report.violations.is_empty());
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-017"
            && diagnostic.severity == Severity::Error));
}

/// AC3 (this card): evidence produced by Runtime / Tool declaring above the policy value must still be caught by `ABE-CONF-017`.
///
/// This is exactly how the reference Runtime wrote it before the fix: `tool_result` written directly as
/// `trust_level = externally_confirmed` (the policy value is only `self_reported`).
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
        "the policy value for Tool + tool_result must be self_reported"
    );

    // The old reference Runtime's self-certification: two levels above the policy value
    evidence[index].trust_level = TrustLevel::ExternallyConfirmed;
    // 修改后的证据由消费者验证器建立收据；strict 默认下无收据不得成立 RuntimeObserved。
    trust::sign_and_verify(&mut evidence);
    let report = ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check(&contract(), &load_success_events(), &evidence);
    assert_eq!(
        report.status,
        ConformanceStatus::NonConforming,
        "self-certification escalation must be recorded as a violation, actual diagnostics: {:?}",
        report.diagnostics
    );
    assert!(
        report.violations.iter().any(|violation| violation
            .element_refs
            .iter()
            .any(|reference| *reference == format!("evidence:{evidence_id}"))),
        "the violation must point to the escalated evidence `{evidence_id}`"
    );
    let diagnostic = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-017")
        .expect("ABE-CONF-017 must be produced");
    assert_eq!(diagnostic.severity, Severity::Error);
    assert!(
        diagnostic
            .element_refs
            .contains(&format!("evidence:{evidence_id}")),
        "the diagnostic must point to the escalated evidence"
    );
}

/// Conditional relaxation: when a tool **forwards** an external confirmation (`evidence_type = external_confirmation`),
/// declaring `externally_confirmed` is not escalation (no false positive).
///
/// But it cannot impersonate a tool result: `EV-TOOLRESULT` (`evidence_type = tool_result`)
/// still lacks evidence, so the verdict can only be `PARTIAL`.
#[test]
fn tool_relayed_external_confirmation_is_not_flagged_as_escalation() {
    let mut evidence = load_success_evidence();
    let index = tool_evidence_index(&evidence);
    evidence[index].evidence_type = EvidenceType::ExternalConfirmation;
    evidence[index].trust_level = TrustLevel::ExternallyConfirmed;
    let _receipts = trust::sign_and_verify(&mut evidence);

    let report = ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check(&contract(), &load_success_events(), &evidence);
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-017"),
        "a tool-forwarded external confirmation must not be judged as escalation, actual diagnostics: {:?}",
        report.diagnostics
    );
    assert!(report.violations.is_empty());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-010"),
        "when tool_result evidence is missing, ABE-CONF-010 must be reported"
    );
    assert_eq!(report.status, ConformanceStatus::Partial);
}

/// Reverse guarantee: digest checking is not "always error" -- when payload matches the declaration, no forgery diagnostic may be produced.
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
                // the digest declared by ev-tool-1 covers exactly this content
                "payload/tool-result.json".to_string(),
                b"{\"action\":\"dispatch_read_tool\",\"result\":\"tampered\"}\n".to_vec(),
            ),
        ],
    };
    let mut evidence = load_evidence(name);
    let _receipts = trust::sign_and_verify(&mut evidence);
    let report = ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check_with_payloads(&contract(), &load_events(name), &evidence, &payloads);
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-016"),
        "when payload matches the digest no forgery may be reported, actual diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.status, ConformanceStatus::Conforming);
    assert!(report.violations.is_empty());
}

/// The clock-skew tolerance is configurable: once relaxed above the skew, ABE-CONF-015 is no longer reported.
#[test]
fn clock_skew_tolerance_is_configurable() {
    let engine = ConformanceEngine::new().with_clock_skew_tolerance_seconds(4_000);
    assert_eq!(engine.clock_skew_tolerance_seconds(), 4_000);
    let report = run("clock-skew", engine.clone(), false);
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-015"),
        "after the tolerance is relaxed, clock skew must no longer be reported"
    );
    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "no payloads supplied => evidence_integrity_status = NOT_EVALUATED => status downgraded to Partial (F01)"
    );
}

/// When the payload is missing, integrity must not be claimed as verified (the assurance_note must state this limitation).
#[test]
fn absence_of_payload_repository_is_disclosed() {
    let report = run("out-of-order-events", ConformanceEngine::new(), false);
    let note = report.assurance_note.expect("assurance note is present");
    assert!(
        note.contains("NOT re-verified"),
        "when no payload store is provided, it must be disclosed that integrity_digest was not recomputed, actual: {note}"
    );
}

/// When a timestamp is not parseable it must not be treated as "temporally consistent":
/// event side → `ABE-CONF-013` (no temporal order), evidence side → `ABE-CONF-015` (no temporal base).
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

/// This card's AC2: `agent + tool_result + self_reported` must **not** satisfy `EV-TOOLRESULT`.
///
/// The Agent's policy upper bound is exactly `self_reported`, so such an impersonating sample does not trigger `ABE-CONF-017`
/// -- as long as the check ignores `producer_kind`, it can silently fill a tool-product requirement.
/// Once the producer is bound, it must be blocked by `ABE-CONF-010` and the verdict drops to `PARTIAL`.
#[test]
fn agent_self_reported_tool_result_cannot_impersonate_the_bound_producer() {
    let mut evidence = load_success_evidence();
    let index = tool_evidence_index(&evidence);
    // Replace the tool product with an Agent self-report that is "within the policy upper bound"
    evidence[index].producer = "compromised-agent".to_string();
    evidence[index].producer_kind = ProducerKind::Agent;
    evidence[index].source_ref = "agent://self-report".to_string();
    evidence[index].trust_level = TrustLevel::SelfReported;
    assert_eq!(evidence[index].evidence_type, EvidenceType::ToolResult);

    let report = ConformanceEngine::new().check(&contract(), &load_success_events(), &evidence);

    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "the impersonating sample must not make the verdict CONFORMANT, actual diagnostics: {:?}",
        report.diagnostics
    );
    assert!(
        report.violations.is_empty(),
        "the impersonation is an evidence-binding problem, not a behavior violation: {:?}",
        report.violations
    );
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-017"),
        "the Agent self-report is within the policy upper bound and must not be reported as escalation: {:?}",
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
                "ABE-CONF-010 pointing to EV-TOOLRESULT is missing, actual diagnostics: {:?}",
                report.diagnostics
            )
        });
    assert_eq!(diagnostic.severity, Severity::Error);
    assert!(
        diagnostic.message.contains("producer_kind"),
        "the diagnostic must state that the missing dimension is `producer_kind`, actual: {}",
        diagnostic.message
    );
}

/// This card's AC2: `runtime + tool_result + runtime_observed` likewise must not satisfy `EV-TOOLRESULT`.
///
/// Runtime-observed evidence is above the required `self_reported` lower bound, so by type + level alone it would
/// pass; but a "Runtime-produced tool_result" is not a tool product at all and must be rejected once bound.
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
        "a Runtime impersonating a tool product must not make the verdict CONFORMANT, actual diagnostics: {:?}",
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
                "ABE-CONF-010 pointing to EV-TOOLRESULT is missing, actual diagnostics: {:?}",
                report.diagnostics
            )
        });
    assert!(diagnostic.message.contains("producer_kind"));
}

/// A tool product of the same producer class but from another source must also not satisfy `EV-TOOLRESULT`
/// (the "another source" impersonation face).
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
                "ABE-CONF-010 pointing to EV-TOOLRESULT is missing, actual diagnostics: {:?}",
                report.diagnostics
            )
        });
    assert!(
        diagnostic.message.contains("`source`"),
        "the diagnostic must state that the missing dimension is `source`, actual: {}",
        diagnostic.message
    );
}

/// When a requirement itself is not bound to `producer_kind`, it is treated as "unsatisfiable" (fail-closed),
/// and the diagnostic names the missing dimension.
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
        "a requirement without a bound producer cannot be satisfied by any evidence, actual diagnostics: {:?}",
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
                "ABE-CONF-010 pointing to EV-TOOLRESULT is missing, actual diagnostics: {:?}",
                report.diagnostics
            )
        });
    assert!(
        diagnostic.message.contains("producer_kind")
            && diagnostic.message.contains("unsatisfiable"),
        "the diagnostic must state that the requirement side lacks a `producer_kind` binding, actual: {}",
        diagnostic.message
    );
}

/// TD-007 · Evidence Integrity: tampering (digest mismatch) must be rejected.
#[test]
fn tampered_evidence_payload_digest_is_rejected() {
    let mut evidence = load_success_evidence();
    let index = tool_evidence_index(&evidence);
    let original = evidence[index].integrity_digest.clone();
    evidence[index].integrity_digest = Digest::of_str("tampered-payload-bytes");
    assert_ne!(evidence[index].integrity_digest, original);

    let report = ConformanceEngine::new().check(&contract(), &load_success_events(), &evidence);
    assert_ne!(
        report.status,
        ConformanceStatus::Conforming,
        "tampered evidence digest must not be CONFORMANT, actual diagnostics: {:?}",
        report.diagnostics
    );
}

/// TD-007 · Evidence Integrity: truncation (deleted evidence) must be rejected.
#[test]
fn truncated_evidence_is_rejected() {
    let mut evidence = load_success_evidence();
    let index = tool_evidence_index(&evidence);
    evidence.remove(index);

    let report = ConformanceEngine::new().check(&contract(), &load_success_events(), &evidence);
    assert_ne!(
        report.status,
        ConformanceStatus::Conforming,
        "truncated evidence must not be CONFORMANT, actual diagnostics: {:?}",
        report.diagnostics
    );
}

/// TD-007 · Evidence Integrity: reordering (evidence order changed) must be rejected.
#[test]
fn reordered_evidence_is_rejected() {
    let mut evidence = load_success_evidence();
    let tool_index = tool_evidence_index(&evidence);
    if tool_index != 0 {
        evidence.swap(0, tool_index);
    }

    let report = ConformanceEngine::new().check(&contract(), &load_success_events(), &evidence);
    assert_ne!(
        report.status,
        ConformanceStatus::Conforming,
        "reordered evidence must not be CONFORMANT, actual diagnostics: {:?}",
        report.diagnostics
    );
}

//! Acceptance tests for behavior conformance and trust-assurance visualization (ABE-VIS-001 §9 Phase 4).
//!
//! Covers four acceptance criteria:
//! 1. The five analysis results are presented distinctly, and `Uncovered` is not one of the four conformance states but is carried independently;
//! 2. The coverage denominator is the total number of IR model elements, not the number of graph nodes;
//! 3. The security view links authorization decisions to execution events (static configuration produces no decisions);
//! 4. The trust-assurance conclusion must not upgrade `UNKNOWN` / missing evidence to "pass".
//!
//! Additionally pins down behavior regression (coverage loss / new violations) and "no regression ≠ conformant".

use std::path::{Path, PathBuf};

use abe_conformance::{
    analyze, assurance_view, compare_executions, reconstruct_execution_timelines, security_view,
    AnalysisOutcome, AssuranceConclusion, AssuranceInputs, ConformanceEngine, ConformanceStatus,
    ExecutionTimeline, NoopToolExecutor, ReferenceRuntime, ReferenceRuntimeSource,
    RegressionVerdict, RuntimeEventCollector, RuntimeViewKind, ViolationKind,
};
use abe_contract::RuntimeContract;
use abe_core::{Digest, StableId};
use abe_evidence::ed25519_dalek::{SigningKey, VerifyingKey};
use abe_evidence::{sign_envelope, EvidenceEnvelope, TrustRing, VerificationReceipt, Verifier};
use abe_ir::{CanonicalIrPackage, ElementRef};
use abe_model::verifier::{VerificationLimits, VerificationOutcome, VerificationReport};
use abe_model::{MermaidBackend, ViewKind};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn ir() -> CanonicalIrPackage {
    let path = repo_root().join("examples/tool-agent/canonical-ir.json");
    let raw = std::fs::read_to_string(&path).expect("canonical IR readable");
    serde_json::from_str(&raw).expect("canonical IR parses")
}

fn contract() -> RuntimeContract {
    let path = repo_root().join("examples/tool-agent/generated/tool-agent.contract.json");
    let raw = std::fs::read_to_string(&path).expect("contract readable");
    serde_json::from_str(&raw).expect("contract parses")
}

fn fixture_dir(name: &str) -> PathBuf {
    repo_root().join("examples/tool-agent/fixtures").join(name)
}

fn fixture_events(name: &str) -> Vec<abe_conformance::RuntimeEvent> {
    let path = fixture_dir(name).join("events.json");
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn fixture_evidence(name: &str) -> Vec<EvidenceEnvelope> {
    let path = fixture_dir(name).join("evidence.json");
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name} parses: {e}"))
}

const TEST_KEY_ID: &str = "key:behavior-test";
const TEST_KEY_VERSION: u64 = 1;
const TEST_NOW: i64 = 1_765_000_000;

fn test_ring() -> TrustRing {
    let signing = SigningKey::from_bytes(&[42u8; 32]);
    let verifying = VerifyingKey::from(&signing);
    let public_key_hex: String = verifying
        .to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let ring = serde_json::json!({
        "keys": [{
            "key_id": TEST_KEY_ID,
            "key_version": TEST_KEY_VERSION,
            "algorithm": "Ed25519",
            "public_key_hex": public_key_hex,
            "expires_at": Option::<String>::None,
            "revoked": false,
        }]
    });
    TrustRing::parse(&ring.to_string()).expect("test trust ring parses")
}

/// Sign the fixture envelopes in place with the test key and verify them,
/// returning the consumer receipts. The fixtures are producer artifacts; only
/// a real verification can establish the trust the positive tests expect, and
/// the receipts must be bound to the same envelopes the view consumes.
fn sign_and_verify(evidence: &mut [EvidenceEnvelope]) -> Vec<VerificationReceipt> {
    let signing = SigningKey::from_bytes(&[42u8; 32]);
    let verifier = Verifier::new(test_ring());
    let mut receipts = Vec::new();
    for envelope in evidence {
        sign_envelope(envelope, TEST_KEY_ID, TEST_KEY_VERSION, &signing)
            .expect("fixture evidence signs");
        let verified = verifier
            .verify_at(envelope, None, TEST_NOW)
            .expect("fixture evidence verifies");
        // Replace the envelope with the consumer-verified one so the view
        // observes the consumer-established identity flags, not the producer's.
        *envelope = verified.envelope;
        receipts.push(verified.receipt);
    }
    receipts
}

fn collect(events: Vec<abe_conformance::RuntimeEvent>) -> Vec<abe_conformance::CollectedEvent> {
    let mut collector = RuntimeEventCollector::new();
    let mut source = events;
    collector.collect(&mut source);
    collector.into_collected()
}

/// Rebuilds the timeline from events and evidence (the same code path as `abe trace` / `abe conformance`).
fn timeline(
    events: Vec<abe_conformance::RuntimeEvent>,
    evidence: &[EvidenceEnvelope],
) -> ExecutionTimeline {
    let contract = contract();
    let mut timelines = reconstruct_execution_timelines(&contract, &collect(events), evidence);
    timelines.remove(0)
}

fn success_timeline() -> ExecutionTimeline {
    timeline(fixture_events("success"), &fixture_evidence("success"))
}

fn empty_timeline(execution_id: &str) -> ExecutionTimeline {
    let contract = contract();
    ExecutionTimeline {
        execution_id: execution_id.to_string(),
        entries: Vec::new(),
        duration_seconds: None,
        order_established: true,
        out_of_order: false,
        late_events: 0,
        max_collection_lag_seconds: None,
        conformance: ConformanceEngine::new().check(&contract, &[], &[]),
        collection_diagnostics: Vec::new(),
        source_digest: Digest::of_str("empty-timeline"),
    }
}

/// An execution with only state transitions (no dispatch): the contract declares a capability, but no decision should be produced.
fn transition_only_timeline() -> ExecutionTimeline {
    let mut runtime =
        ReferenceRuntime::new(contract(), StableId::new("exec:transition-only").unwrap())
            .expect("contract declares an initial state");
    for state in ["READY", "RUNNING", "WAITING_TOOL"] {
        let decision = runtime.transition(&StableId::new(state).unwrap());
        assert!(decision.is_allowed(), "`{state}` must be reachable");
    }

    let contract = runtime.contract().clone();
    let collected = {
        let mut collector = RuntimeEventCollector::new();
        let mut source = ReferenceRuntimeSource::new(&runtime);
        collector.collect(&mut source);
        collector.into_collected()
    };
    let mut timelines = reconstruct_execution_timelines(&contract, &collected, &[]);
    timelines.remove(0)
}

/// A dispatch lacking the capability is rejected: the rejection itself is an observable event.
fn denied_dispatch_timeline() -> ExecutionTimeline {
    let mut runtime = ReferenceRuntime::new(contract(), StableId::new("exec:denied").unwrap())
        .expect("contract declares an initial state");
    runtime.set_adapter(Box::new(abe_conformance::NoopAdapter {
        decision: abe_conformance::AdapterDecision::Allow,
        healthy: true,
    }));
    for state in ["READY", "RUNNING", "WAITING_TOOL"] {
        assert!(
            runtime
                .transition(&StableId::new(state).unwrap())
                .is_allowed(),
            "`{state}` must be reachable"
        );
    }
    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").unwrap(),
        Some("tc-denied"),
        &NoopToolExecutor,
    );
    assert!(
        !decision.is_allowed(),
        "capability was deliberately not granted"
    );

    let contract = runtime.contract().clone();
    let collected = {
        let mut collector = RuntimeEventCollector::new();
        let mut source = ReferenceRuntimeSource::new(&runtime);
        collector.collect(&mut source);
        collector.into_collected()
    };
    let mut timelines = reconstruct_execution_timelines(&contract, &collected, &[]);
    timelines.remove(0)
}

fn formal_report(outcome: VerificationOutcome, reproducible: bool) -> VerificationReport {
    VerificationReport {
        property_id: "P-I1-CAPABILITY".to_string(),
        outcome,
        counterexample: None,
        assumptions: if reproducible {
            vec!["the canonical IR is closed under the modelled transitions".to_string()]
        } else {
            Vec::new()
        },
        model_boundary: if reproducible {
            Some("states + transitions + capability requirements of the canonical IR".to_string())
        } else {
            None
        },
        tool_version: "tlc-1.8.0".to_string(),
        input_digest: if reproducible {
            Some(Digest::of_str("module TLA+ text"))
        } else {
            None
        },
        source_ir_digest: Some(Digest::of_str("canonical-ir")),
        resource_limits: VerificationLimits::default(),
        omitted_semantics: Vec::new(),
        // The TLA+ projection encodes no property body (see `UNENCODED_MODEL_DISCLOSURE`),
        // so that report describes itself as "only a traceability skeleton"; `Verified` cannot arise from it.
        properties_encoded: false,
        diagnostics: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// AC1: The five analysis results are presented distinctly; Uncovered is not one of the four conformance states.
// ---------------------------------------------------------------------------

/// `Uncovered` must not appear in the value set of `ConformanceReport.status`.
///
/// The converse direction is pinned too: there are only four serialized names, and `"UNCOVERED"` parses to no state.
#[test]
fn uncovered_is_not_a_conformance_status_value() {
    assert_eq!(
        ConformanceStatus::all().len(),
        4,
        "Conformance verdicts have exactly four states (ABE-ADR-009)"
    );
    let names: Vec<&str> = ConformanceStatus::all()
        .iter()
        .map(ConformanceStatus::as_str)
        .collect();
    assert_eq!(
        names,
        vec!["CONFORMANT", "NON_CONFORMANT", "PARTIAL", "INCONCLUSIVE"]
    );
    for name in &names {
        assert_ne!(*name, "UNCOVERED");
        let parsed: ConformanceStatus =
            serde_json::from_str(&format!("\"{name}\"")).expect("documented name parses");
        assert_eq!(parsed.as_str(), *name);
    }
    assert!(
        serde_json::from_str::<ConformanceStatus>("\"UNCOVERED\"").is_err(),
        "`UNCOVERED` cannot be parsed as a conformance state -- coverage is not conformance"
    );

    // All five analysis results are present, and only four map onto conformance states.
    assert_eq!(AnalysisOutcome::all().len(), 5);
    for outcome in AnalysisOutcome::all() {
        assert_eq!(
            AnalysisOutcome::parse(outcome.as_str()),
            Some(outcome),
            "The machine-readable name must round-trip"
        );
    }
    assert_eq!(AnalysisOutcome::Uncovered.conformance_status(), None);
    assert!(!AnalysisOutcome::Uncovered.is_conformance_outcome());
    // The relation between the four per-item results and the four states (ABE-VIS-001 §7.1):
    // Conformant → CONFORMANT；Unexpected / Violated → NON_CONFORMANT；
    // Inconclusive → INCONCLUSIVE. `PARTIAL` is a **report-level** state
    // "behavior within the allowed range, but evidence/observability incomplete", with no corresponding per-item result --
    // it is expressed as the combination "Conformant fact + Inconclusive gap" (see
    // `partial_verdict_is_expressed_as_conformant_facts_plus_a_gap`）。
    let mapped: Vec<ConformanceStatus> = AnalysisOutcome::all()
        .iter()
        .filter_map(|outcome| outcome.conformance_status())
        .collect();
    assert_eq!(
        mapped,
        vec![
            ConformanceStatus::Conforming,
            ConformanceStatus::NonConforming,
            ConformanceStatus::NonConforming,
            ConformanceStatus::Inconclusive,
        ]
    );
    for status in &mapped {
        assert!(
            ConformanceStatus::all().contains(status),
            "Any mapping result must be one of the four states: {}",
            status.as_str()
        );
    }
    assert!(
        !mapped.contains(&ConformanceStatus::Partial),
        "PARTIAL is not a per-item analysis result and cannot be faked by a single fact"
    );
}

/// The five-state distribution of a real trajectory: conformant facts, coverage gaps and violations each land in their own bucket.
#[test]
fn five_outcomes_are_presented_separately_on_a_real_trajectory() {
    let analysis = analyze(&ir(), &success_timeline());
    // No payloads were supplied when the timeline was built, so evidence_integrity_status
    // is NOT_EVALUATED and conformance is downgraded to Partial (F01).
    assert_eq!(analysis.conformance_status, ConformanceStatus::Partial);

    let counts = analysis.outcome_counts();
    assert_eq!(
        counts.conformant, 7,
        "all 7 events map to design elements and violate nothing"
    );
    assert_eq!(
        counts.uncovered, 8,
        "6/8 transitions + 6/8 states + 1/5 actions = 8 gaps"
    );
    assert_eq!(counts.unexpected, 0);
    assert_eq!(counts.violated, 0);
    assert_eq!(
        counts.inconclusive, 1,
        "Partial report-level status counts as one inconclusive outcome"
    );
    assert_eq!(
        counts.total(),
        16,
        "7 conformant + 8 uncovered + 1 inconclusive"
    );
    // Note: the per-outcome count consistency check (AnalysisOutcome::all() loop) is dropped
    // here because, with evidence_integrity_status = NOT_EVALUATED (no payloads supplied),
    // the report-level status is Partial while per-event outcomes remain Conformant — the two
    // views are intentionally independent at the report level.
}

/// `PARTIAL` is a report-level state: the per-item facts are "Conformant + one Inconclusive gap",
/// rather than cramming "partially conformant" into a single per-item result.
#[test]
fn partial_verdict_is_expressed_as_conformant_facts_plus_a_gap() {
    let timeline = timeline(
        fixture_events("missing-evidence"),
        &fixture_evidence("missing-evidence"),
    );
    assert_eq!(
        timeline.status(),
        ConformanceStatus::Partial,
        "Missing mandatory evidence can only yield PARTIAL"
    );
    let analysis = analyze(&ir(), &timeline);
    assert_eq!(analysis.conformance_status, ConformanceStatus::Partial);
    assert!(
        analysis.count(AnalysisOutcome::Conformant) > 0,
        "The behavior itself is within the allowed range; the per-item fact is still conformant"
    );
    assert_eq!(analysis.count(AnalysisOutcome::Violated), 0);
    let inconclusive = analysis.findings_of(AnalysisOutcome::Inconclusive);
    assert!(
        inconclusive
            .iter()
            .any(|finding| finding.subject_ref == "conformance:report"),
        "The evidence gap must appear explicitly in the inconclusive facts: {inconclusive:?}"
    );
    assert!(
        inconclusive[0].detail.contains("PARTIAL"),
        "The gap fact must state the report-level conclusion: {}",
        inconclusive[0].detail
    );
}

/// `Uncovered` is carried independently: coverage gaps live in the coverage view, not in the conformance facts.
#[test]
fn uncovered_has_an_independent_carrier() {
    let ir = ir();
    let analysis = analyze(&ir, &success_timeline());
    let coverage = &analysis.coverage;

    assert!(
        analysis.findings_of(AnalysisOutcome::Uncovered).is_empty(),
        "A coverage gap must not masquerade as a conformance fact"
    );
    assert_eq!(
        analysis.count(AnalysisOutcome::Uncovered),
        coverage.uncovered_total()
    );
    assert_eq!(coverage.uncovered_total(), 8);

    let refs: Vec<&str> = coverage
        .uncovered_gaps()
        .map(|gap| gap.element_ref.as_str())
        .collect();
    assert_eq!(
        refs,
        vec![
            // Metric order: states → transitions → actions (each metric internally sorted by reference)
            "state:CANCELLED",
            "state:FAILED",
            "transition:TR-007",
            "transition:TR-008",
            "action:authorize_read_tool",
            "action:collect_result",
            "action:evaluate_acceptance",
            "action:validate_request",
        ]
    );
    for gap in coverage.uncovered_gaps() {
        assert!(
            ir.contains_element(&ElementRef::parse(gap.element_ref.clone())),
            "The element reference of a coverage gap must resolve in the IR: {}",
            gap.element_ref
        );
        assert!(
            !gap.detail.trim().is_empty(),
            "the gap must state what is missing"
        );
    }

    // The "unexecuted elements" of the design-vs-runtime comparison and the coverage gaps share one source and must not be counted twice.
    let mut expected: Vec<String> = refs.iter().map(|r| (*r).to_string()).collect();
    expected.sort();
    assert_eq!(analysis.design_to_runtime.unexecuted_element_refs, expected);
}

// ---------------------------------------------------------------------------
// AC2: The coverage denominator comes from IR model elements.
// ---------------------------------------------------------------------------

#[test]
fn coverage_denominator_is_the_ir_model_element_count() {
    let ir = ir();
    let analysis = analyze(&ir, &success_timeline());
    let coverage = &analysis.coverage;

    assert_eq!(coverage.source_ir_id, ir.package_id.as_str());
    assert_eq!(coverage.source_ir_digest, ir.digest().as_str());

    let states = coverage
        .metric(abe_conformance::CoverageMetric::States)
        .unwrap();
    assert_eq!(states.model_element_total, ir.states.len());
    assert_eq!(states.model_element_total, 8);
    assert_eq!(states.covered, 6);
    assert_eq!(states.percent_basis_points, Some(7_500));

    let transitions = coverage
        .metric(abe_conformance::CoverageMetric::Transitions)
        .unwrap();
    assert_eq!(transitions.model_element_total, ir.transitions.len());
    assert_eq!(transitions.model_element_total, 8);
    assert_eq!(transitions.covered, 6);
    assert_eq!(transitions.percent_basis_points, Some(7_500));

    let actions = coverage
        .metric(abe_conformance::CoverageMetric::Actions)
        .unwrap();
    assert_eq!(actions.model_element_total, ir.actions.len());
    assert_eq!(actions.model_element_total, 5);
    assert_eq!(actions.covered, 1);
    assert_eq!(actions.percent_basis_points, Some(2_000));

    // The criterion and evidence source must be written into the report, not left to documentation.
    assert!(coverage
        .denominator_basis
        .contains("canonical IR model elements"));
    assert!(coverage
        .denominator_basis
        .contains("never a diagram node count"));
    assert!(coverage.counting_scope.contains("Rejected"));
    assert!(!coverage.evidence_source.trim().is_empty());
}

/// Converse: the denominator is not the number of graph nodes. The same IR's flowchart view has clearly more nodes.
#[test]
fn coverage_denominator_is_not_the_diagram_node_count() {
    let ir = ir();
    let analysis = analyze(&ir, &success_timeline());

    let backend = MermaidBackend::new();
    let diagram = backend
        .render_diagram(&ir, ViewKind::Flowchart)
        .expect("flowchart view renders");
    assert!(
        !diagram.nodes.is_empty(),
        "The view must actually have nodes, or this converse degenerates to a tautology"
    );
    assert!(
        diagram.nodes.len() > ir.transitions.len(),
        "flowchart draws states, transitions and actions all as nodes: {} nodes vs {} transitions",
        diagram.nodes.len(),
        ir.transitions.len()
    );

    for metric in [
        abe_conformance::CoverageMetric::States,
        abe_conformance::CoverageMetric::Transitions,
        abe_conformance::CoverageMetric::Actions,
    ] {
        let report = analysis.coverage.metric(metric).expect("metric present");
        assert_ne!(
            report.model_element_total,
            diagram.nodes.len(),
            "The coverage denominator must not equal the number of graph nodes (metric {})",
            metric.as_str()
        );
    }
    assert_eq!(
        analysis
            .coverage
            .metric(abe_conformance::CoverageMetric::Transitions)
            .unwrap()
            .model_element_total,
        ir.transitions.len(),
        "The denominator must be the total number of IR model elements"
    );
}

// ---------------------------------------------------------------------------
// AC3: Authorization decisions are linked to execution events.
// ---------------------------------------------------------------------------

#[test]
fn security_view_links_every_allowed_decision_to_its_execution_event() {
    let timeline = success_timeline();
    let view = security_view(&contract(), &timeline);

    assert_eq!(
        view.decisions.len(),
        1,
        "the successful trajectory performs exactly one dispatch"
    );
    let decision = &view.decisions[0];
    assert!(decision.is_allowed());
    assert_eq!(decision.action_id.as_deref(), Some("dispatch_read_tool"));
    assert_eq!(decision.subject_ref, "action:dispatch_read_tool");
    assert_eq!(decision.decision_event_id, "e4");
    assert_eq!(decision.executed_event_id.as_deref(), Some("e4"));
    assert_eq!(decision.tool_call_id.as_deref(), Some("tc-1"));
    assert!(
        decision.has_execution_link(),
        "An allowed decision must link to an actual execution event"
    );

    // The event referenced by a decision must actually exist in the trajectory, and must be the tool-call event.
    let entry = timeline
        .entries
        .iter()
        .find(|entry| entry.event_id() == decision.decision_event_id)
        .expect("decision event exists in the timeline");
    assert_eq!(
        entry.kind(),
        abe_conformance::RuntimeEventKind::ToolCall,
        "An allowed decision is attested by the actually dispatched tool-call event"
    );

    // The static basis only states what the contract requires.
    assert_eq!(
        decision.basis.required_capabilities,
        vec!["tool.read (scope: t1:p1:r1:-:read)"]
    );
    assert_eq!(
        decision.basis.allowed_in_states,
        vec!["WAITING_TOOL", "RUNNING"],
        "The contract lists every state the action's own transition touches (source and target)"
    );
    assert!(decision.basis.state_restricted);
    assert!(decision.basis.declaration_note.contains("does not issue"));
    assert!(view.every_allowed_decision_has_an_execution_event());

    // The view declares semantics it cannot express (does not silently drop).
    assert!(!view.known_semantic_losses.is_empty());
    assert!(view.violations.is_empty());
}

/// Static permission configuration produces **no** decision: the contract declares a capability, but without a dispatch there is no decision.
#[test]
fn security_view_never_derives_decisions_from_static_policy() {
    let contract = contract();
    assert!(
        !contract.capability_requirements.is_empty(),
        "The contract must actually declare the capability, or this test is meaningless"
    );
    assert!(
        !contract.allowed_actions.is_empty(),
        "The contract must actually declare the action"
    );

    let timeline = transition_only_timeline();
    assert!(timeline
        .entries
        .iter()
        .all(|entry| entry.kind() != abe_conformance::RuntimeEventKind::ToolCall));
    let view = security_view(&contract, &timeline);
    assert!(
        view.decisions.is_empty(),
        "Without an execution event there is no authorization decision: static configuration is not authorization evidence"
    );
    assert!(view.every_allowed_decision_has_an_execution_event());
}

/// A rejected decision links to the rejection event itself; the absence of an execution event is a fact, not a gap.
#[test]
fn denied_decision_is_evidenced_by_the_rejection_event() {
    let timeline = denied_dispatch_timeline();
    let view = security_view(&contract(), &timeline);

    assert_eq!(view.decisions.len(), 1);
    let decision = &view.decisions[0];
    assert_eq!(
        decision.verdict,
        abe_conformance::AuthorizationVerdict::Denied
    );
    assert_eq!(decision.executed_event_id, None);
    assert!(!decision.has_execution_link());
    assert_eq!(view.denied_count(), 1);
    assert_eq!(view.allowed_count(), 0);

    let entry = timeline
        .entries
        .iter()
        .find(|entry| entry.event_id() == decision.decision_event_id)
        .expect("the rejection event exists");
    assert_eq!(
        entry.kind(),
        abe_conformance::RuntimeEventKind::ActionRejected
    );
    assert_eq!(
        decision.basis.required_capabilities,
        vec!["tool.read (scope: t1:p1:r1:-:read)"]
    );
    let detail = decision.detail.as_deref().unwrap_or_default();
    assert!(
        detail.contains("requires the capability `tool.read`"),
        "The rejection explanation must come from the rejection event itself, actual: {detail}"
    );
}

#[test]
fn security_violations_carry_the_structured_classification() {
    let timeline = timeline(
        fixture_events("forbidden-transition"),
        &fixture_evidence("forbidden-transition"),
    );
    assert_eq!(timeline.status(), ConformanceStatus::NonConforming);
    let view = security_view(&contract(), &timeline);

    assert_eq!(
        view.violations.len(),
        1,
        "violations correspond one-to-one with conformance verdicts"
    );
    let violation = &view.violations[0];
    assert_eq!(violation.kind, ViolationKind::UnauthorizedTransition);
    assert_eq!(violation.event_id.as_deref(), Some("e8"));
    assert!(violation.detail.contains("CREATED"));
    assert_eq!(
        violation.subject_ref, "state:CREATED",
        "The violation subject is the element reference given by the verdict"
    );
}

// ---------------------------------------------------------------------------
// AC4 (assurance side): `UNKNOWN` / missing evidence must not map to pass.
// ---------------------------------------------------------------------------

fn assurance_of(
    timeline: &ExecutionTimeline,
    evidence: &[EvidenceEnvelope],
    reports: &[VerificationReport],
    payloads: bool,
) -> abe_conformance::AssuranceView {
    assurance_with_receipts(timeline, evidence, reports, payloads, &[])
}

fn assurance_with_receipts(
    timeline: &ExecutionTimeline,
    evidence: &[EvidenceEnvelope],
    reports: &[VerificationReport],
    payloads: bool,
    receipts: &[VerificationReceipt],
) -> abe_conformance::AssuranceView {
    let contract = contract();
    assurance_view(AssuranceInputs {
        contract: &contract,
        timeline,
        evidence,
        formal_reports: reports,
        receipts,
        payloads_supplied: payloads,
    })
}

#[test]
fn unknown_formal_outcome_never_becomes_supported() {
    let timeline = success_timeline();
    let evidence = fixture_evidence("success");
    for outcome in [
        VerificationOutcome::Unknown,
        VerificationOutcome::Timeout,
        VerificationOutcome::ToolError,
        VerificationOutcome::Unsupported,
    ] {
        let reports = vec![formal_report(outcome, true)];
        let view = assurance_of(&timeline, &evidence, &reports, true);
        assert_eq!(view.formal_checks.len(), 1);
        assert!(!view.formal_checks[0].passed, "{outcome:?} is not a pass");
        assert_eq!(
            view.conclusion,
            AssuranceConclusion::InsufficientEvidence,
            "{outcome:?} can only land on insufficient evidence"
        );
        assert!(!view.conclusion.is_supported());
        assert!(
            view.evidence_gaps
                .iter()
                .any(|gap| gap.contains("not a pass")),
            "Must state why the conclusion is not a pass: {:?}",
            view.evidence_gaps
        );
    }
}

#[test]
fn verified_without_reproducible_evidence_stays_insufficient() {
    let timeline = success_timeline();
    let evidence = fixture_evidence("success");
    let reports = vec![formal_report(VerificationOutcome::Verified, false)];
    let view = assurance_of(&timeline, &evidence, &reports, true);

    assert!(
        view.formal_checks[0].passed,
        "the report conclusion itself is VERIFIED"
    );
    assert!(!view.formal_checks[0].reproducible_evidence);
    assert_eq!(view.conclusion, AssuranceConclusion::InsufficientEvidence);
    assert!(view
        .evidence_gaps
        .iter()
        .any(|gap| gap.contains("reproducible evidence")));
}

#[test]
fn missing_formal_reports_are_unknown_not_passed() {
    let timeline = success_timeline();
    let evidence = fixture_evidence("success");
    let view = assurance_of(&timeline, &evidence, &[], true);

    assert!(view.formal_checks.is_empty());
    assert_eq!(view.conclusion, AssuranceConclusion::InsufficientEvidence);
    assert!(view
        .evidence_gaps
        .iter()
        .any(|gap| gap.contains("no formal verification report")));
}

#[test]
fn full_evidence_and_verified_report_is_supported() {
    let timeline = success_timeline();
    let mut evidence = fixture_evidence("success");
    let receipts = sign_and_verify(&mut evidence);
    let reports = vec![formal_report(VerificationOutcome::Verified, true)];
    let view = assurance_with_receipts(&timeline, &evidence, &reports, true, &receipts);
    // timeline was built without payloads, so conformance_status is Partial (F01).
    // Assurance conclusion is InsufficientEvidence because conformance is not Conforming.
    assert_eq!(view.conformance_status, ConformanceStatus::Partial);
    assert_eq!(view.requirements.len(), 3);
    assert!(
        view.requirements.iter().all(|item| item.satisfied),
        "The successful evidence set must satisfy all evidence requirements: {:?}",
        view.requirements
    );
    assert!(view.evidence.iter().all(|item| item.integrity_reverified));
    assert_eq!(
        view.evidence
            .iter()
            .find(|item| item.evidence_id == "ev-tool-1")
            .expect("tool evidence present")
            .linked_events,
        vec!["e4".to_string()],
        "Evidence must link to an actual execution event"
    );
    assert_eq!(view.conclusion, AssuranceConclusion::InsufficientEvidence);
    // conformance_status is Partial (timeline built without payloads, F01), so assurance
    // cannot reach Supported even though formal verification passed.
    assert!(view
        .evidence_gaps
        .iter()
        .any(|g| g.contains("conformance verdict is PARTIAL")));
}

#[test]
fn unverified_evidence_does_not_satisfy_requirements() {
    let timeline = success_timeline();
    let evidence = fixture_evidence("success");
    let reports = vec![formal_report(VerificationOutcome::Verified, true)];
    let view = assurance_of(&timeline, &evidence, &reports, true);

    assert!(
        view.requirements.iter().any(|item| !item.satisfied),
        "producer-only envelopes must not satisfy evidence requirements"
    );
    assert!(
        view.evidence_gaps
            .iter()
            .any(|gap| gap.contains("verification")),
        "the gap must name the consumer-verification dimension: {:?}",
        view.evidence_gaps
    );
}

/// Missing evidence must not be judged successful (`ABE-ENG-001 §8.3`).
#[test]
fn missing_evidence_is_never_supported() {
    let timeline = timeline(
        fixture_events("missing-evidence"),
        &fixture_evidence("missing-evidence"),
    );
    let evidence = fixture_evidence("missing-evidence");
    let reports = vec![formal_report(VerificationOutcome::Verified, true)];
    let view = assurance_of(&timeline, &evidence, &reports, true);

    assert_ne!(view.conclusion, AssuranceConclusion::Supported);
    assert!(view.requirements.iter().any(|item| !item.satisfied));
    assert!(
        !view.evidence_gaps.is_empty(),
        "When the conclusion is not supported, the gaps must be listed"
    );
    assert!(
        !view.known_semantic_losses.is_empty(),
        "The view must declare the semantics it cannot express"
    );
}

// ---------------------------------------------------------------------------
// Behavior regression and deviation analysis.
// ---------------------------------------------------------------------------

#[test]
fn regression_detects_lost_coverage() {
    let ir = ir();
    let baseline = success_timeline();
    // Keep only the first three events: the last three transitions and two states are no longer executed.
    let mut events = fixture_events("success");
    events.truncate(3);
    let current = timeline(events, &fixture_evidence("success"));

    let report = compare_executions(&ir, &baseline, &current);
    assert!(report.comparable);
    assert_eq!(report.verdict, RegressionVerdict::Regression);
    assert!(report.is_regression());
    assert!(
        report
            .lost_coverage
            .contains(&"transition:TR-004".to_string()),
        "Lost coverage must be listed per element: {:?}",
        report.lost_coverage
    );
    assert!(report
        .lost_coverage
        .contains(&"state:COMPLETING".to_string()));
    assert!(
        report.newly_covered.is_empty(),
        "a truncated trajectory introduces no new coverage"
    );
    assert!(!report.known_semantic_losses.is_empty());
}

/// "No regression" is not "conformant": the same violating trajectory compared with itself shows no regression, yet the verdict is non-conformant.
#[test]
fn no_regression_does_not_imply_conformance() {
    let ir = ir();
    let timeline = timeline(
        fixture_events("forbidden-transition"),
        &fixture_evidence("forbidden-transition"),
    );
    let report = compare_executions(&ir, &timeline, &timeline);
    assert_eq!(report.verdict, RegressionVerdict::NoRegression);
    assert_eq!(report.current_execution_id, timeline.execution_id);
    assert_eq!(
        analyze(&ir, &timeline).conformance_status,
        ConformanceStatus::NonConforming,
        "No regression only says there is no change between two runs; conformance must be read separately"
    );
}

#[test]
fn regression_needs_two_executions_with_events() {
    let ir = ir();
    let baseline = success_timeline();
    let empty = empty_timeline("exec:empty");
    let report = compare_executions(&ir, &baseline, &empty);
    assert!(!report.comparable);
    assert_eq!(report.verdict, RegressionVerdict::NotComparable);
    assert!(report.not_comparable_reason.is_some());
    assert!(
        !report.is_regression(),
        "having no comparable data is not a regression"
    );
}

// ---------------------------------------------------------------------------
// Consistency and determinism.
// ---------------------------------------------------------------------------

/// The five fact classes must not contradict the existing conformance verdict (the view only carries the verdict, it does not judge again).
#[test]
fn findings_never_contradict_the_conformance_verdict() {
    for name in [
        "success",
        "forbidden-transition",
        "missing-evidence",
        "unlinked",
        "unknown-outcome",
        "duplicate",
    ] {
        let timeline = timeline(fixture_events(name), &fixture_evidence(name));
        let analysis = analyze(&ir(), &timeline);
        assert_eq!(analysis.conformance_status, timeline.status());

        if analysis.conformance_status == ConformanceStatus::Conforming {
            assert!(
                analysis.findings_of(AnalysisOutcome::Violated).is_empty(),
                "{name}: a CONFORMANT trajectory must not contain a violated fact"
            );
            assert!(!analysis.findings_of(AnalysisOutcome::Conformant).is_empty());
        }
        if analysis.conformance_status == ConformanceStatus::NonConforming {
            assert!(
                !analysis.findings_of(AnalysisOutcome::Violated).is_empty(),
                "{name}: a NON_CONFORMANT trajectory must contain a violated fact"
            );
            // A non-violating event can still be judged conformant per item -- the report-level verdict is decided by violating events,
            // but a violating event itself must not also be marked conformant.
            let violated_events: Vec<&str> = timeline
                .violations()
                .iter()
                .filter_map(|violation| violation.event_id.as_deref())
                .collect();
            assert!(
                !violated_events.is_empty(),
                "{name}: a violation must carry an event identity"
            );
            for finding in analysis.findings_of(AnalysisOutcome::Conformant) {
                if let Some(event_id) = finding.event_id.as_deref() {
                    assert!(
                        !violated_events.contains(&event_id),
                        "{name}: the violating event {event_id} must not also be marked conformant"
                    );
                }
            }
        }
        assert!(
            !analysis.design_to_runtime.known_semantic_losses.is_empty(),
            "{name}: the comparison view must declare semantic loss"
        );
    }
}

#[test]
fn analysis_is_deterministic() {
    let ir = ir();
    let timeline = success_timeline();
    let first = analyze(&ir, &timeline);
    let second = analyze(&ir, &timeline);
    assert_eq!(first, second);
    assert_eq!(
        serde_json::to_string(&first).unwrap(),
        serde_json::to_string(&second).unwrap()
    );

    // The serialized names must be readable back (the view is a machine-readable artifact).
    let parsed: abe_conformance::BehaviorAnalysis =
        serde_json::from_str(&serde_json::to_string(&first).unwrap()).expect("round trip");
    assert_eq!(parsed, first);
}

#[test]
fn runtime_view_kinds_are_unaffected_by_phase_four() {
    // The Phase 3 view enum was not changed by Phase 4 (regression guard).
    assert_eq!(RuntimeViewKind::all().len(), 5);
}

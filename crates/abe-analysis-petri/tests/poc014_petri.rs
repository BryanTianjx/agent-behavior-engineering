//! POC-014 integration test: Petri net deadlock and reachability analysis (ABE-ENG-001 §12.4).
//!
//! Covers two dimensions:
//! - **Deadlock**: `fixtures/petri/mutual-wait.petri.json` (A/B mutually waiting for resources) and
//!   `fixtures/petri/stuck-state.ir.json` (a non-terminal dead end after projection);
//! - **Reachability**: `fixtures/petri/reachable-flow.ir.json` (all reachable, normal completion),
//!   `fixtures/petri/unreachable-state.ir.json` (an unreachable state exists) and
//!   `examples/tool-agent/canonical-ir.json` (a real PoC model).
//!
//! Also includes a regression assertion: **a terminal place holding a token with no outgoing edge is not a deadlock** — the old implementation treated such
//! places as deadlock candidates and falsely reported "normal completion" as a defect.

use std::path::{Path, PathBuf};

use abe_analysis_petri::{project_to_petri_net, PetriAnalyzer, PetriNet, PetriVerifier};
use abe_ir::CanonicalIrPackage;
use abe_model::{FormalVerifier, Property, VerificationLimits, VerificationOutcome};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn petri_fixture(name: &str) -> PathBuf {
    repo_root().join("fixtures/petri").join(name)
}

fn tool_agent_ir() -> PathBuf {
    repo_root().join("examples/tool-agent/canonical-ir.json")
}

fn load_net(path: &Path) -> PetriNet {
    let raw = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("{} is not a valid P/T net: {e}", path.display()))
}

fn load_ir(path: &Path) -> CanonicalIrPackage {
    let raw = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    CanonicalIrPackage::from_json(&raw)
        .unwrap_or_else(|e| panic!("{} is not a valid canonical IR: {e}", path.display()))
}

// ---------------------------------------------------------------------------
// Deadlock dimension
// ---------------------------------------------------------------------------

#[test]
fn mutual_wait_fixture_reports_a_reachable_deadlock() {
    let net = load_net(&petri_fixture("mutual-wait.petri.json"));
    let analyzer = PetriAnalyzer::new();

    let deadlock = analyzer.analyze_deadlock(&net);
    assert!(
        deadlock.has_deadlock,
        "A holds r1 while B holds r2 must be reported as a deadlock"
    );
    assert!(
        deadlock.is_conclusive(),
        "the fixture is finite and small: exploration must not truncate"
    );
    assert_eq!(
        deadlock.deadlock_places,
        vec!["a_hold".to_string(), "b_hold".to_string()],
        "the deadlock marking is exactly {{a_hold, b_hold}}"
    );
    assert_eq!(deadlock.deadlock_markings.len(), 1);
    assert_eq!(
        deadlock.deadlock_markings[0].get("a_hold"),
        Some(&1),
        "counterexample marking must be reproducible: {deadlock:?}"
    );
    // Both paths (A completing first and B completing first) exist, so the terminal marking is reachable — deadlock is **possible**
    // interleaving, not an inevitable outcome. The analyzer must report "a deadlock path exists" while retaining the terminal count.
    assert_eq!(deadlock.final_markings, 2, "both completion markings exist");
    assert_eq!(deadlock.explored_markings, 6, "6 reachable markings");
}

#[test]
fn mutual_wait_fixture_keeps_every_place_reachable() {
    let net = load_net(&petri_fixture("mutual-wait.petri.json"));
    let reachability = PetriAnalyzer::new().analyze_reachability(&net);

    assert!(
        reachability.unreachable_places.is_empty(),
        "every place is reachable on some interleaving: {:?}",
        reachability.unreachable_places
    );
    assert_eq!(reachability.reachable_places, net.places.len());
    assert!(reachability.reached_final_marking);
    assert!(!reachability.truncated);
    assert!(
        !reachability.has_cycle,
        "the mutual-wait net has no cyclic marking graph"
    );
}

#[test]
fn stuck_state_ir_projects_to_a_deadlock() {
    let ir = load_ir(&petri_fixture("stuck-state.ir.json"));
    let net = project_to_petri_net(&ir);

    let deadlock = PetriAnalyzer::new().analyze_deadlock(&net);
    assert!(
        deadlock.has_deadlock,
        "a reachable non-terminal sink is a deadlock"
    );
    assert_eq!(deadlock.deadlock_places, vec!["place_STUCK".to_string()]);
}

/// Regression: a terminal place with no outgoing edge is "normal completion" and must not be reported as a deadlock (the old implementation falsely reported it).
#[test]
fn terminal_sink_is_not_reported_as_deadlock() {
    let ir = load_ir(&petri_fixture("unreachable-state.ir.json"));
    let net = project_to_petri_net(&ir);
    let report = PetriAnalyzer::new().analyze_deadlock(&net);

    assert!(
        !report.has_deadlock,
        "terminal_success with no outgoing transition must not be a deadlock: {report:?}"
    );
    assert_eq!(report.final_markings, 1, "the flow must be able to finish");
}

// ---------------------------------------------------------------------------
// Reachability dimension
// ---------------------------------------------------------------------------

#[test]
fn reachable_flow_ir_has_no_deadlock_and_no_unreachable_place() {
    let ir = load_ir(&petri_fixture("reachable-flow.ir.json"));
    let net = project_to_petri_net(&ir);
    let analyzer = PetriAnalyzer::new();

    let reachability = analyzer.analyze_reachability(&net);
    assert!(
        reachability.all_places_reachable(),
        "CREATED -> DONE must reach every place: {:?}",
        reachability.unreachable_places
    );
    assert_eq!(reachability.reachable_places, 2);
    assert!(reachability.reached_final_marking);

    let deadlock = analyzer.analyze_deadlock(&net);
    assert!(!deadlock.has_deadlock, "{deadlock:?}");
    assert_eq!(deadlock.final_markings, 1);
}

#[test]
fn unreachable_state_ir_reports_the_orphan_place() {
    let ir = load_ir(&petri_fixture("unreachable-state.ir.json"));
    let net = project_to_petri_net(&ir);

    let reachability = PetriAnalyzer::new().analyze_reachability(&net);
    assert_eq!(
        reachability.unreachable_places,
        vec!["place_ORPHAN".to_string()]
    );
    assert!(!reachability.all_places_reachable());
    assert_eq!(reachability.reachable_places, 2);
}

#[test]
fn tool_agent_ir_deadlocks_nowhere_and_only_cancelled_is_unreachable() {
    let ir = load_ir(&tool_agent_ir());
    let net = project_to_petri_net(&ir);
    let analyzer = PetriAnalyzer::new();

    let deadlock = analyzer.analyze_deadlock(&net);
    assert!(
        !deadlock.has_deadlock,
        "the tool-agent flow must not deadlock: {deadlock:?}"
    );
    assert!(deadlock.is_conclusive());
    assert!(deadlock.final_markings >= 1, "a normal completion exists");

    let reachability = analyzer.analyze_reachability(&net);
    // Fact: the IR of examples/tool-agent has no transition to CANCELLED,
    // so that state is unreachable after projection. This is a genuine gap in the example model (recorded in
    // fixtures/petri/README.md), not an analyzer defect.
    assert_eq!(
        reachability.unreachable_places,
        vec!["place_CANCELLED".to_string()],
        "only CANCELLED lacks an incoming transition in the example IR"
    );
    assert_eq!(reachability.reachable_places, net.places.len() - 1);
    assert!(reachability.reached_final_marking);
    assert!(
        reachability.has_cycle,
        "RUNNING <-> WAITING_TOOL forms a marking-graph cycle"
    );
}

// ---------------------------------------------------------------------------
// FormalVerifier adapter: mapping of counterexample / UNKNOWN
// ---------------------------------------------------------------------------

fn property(kind: &str) -> Property {
    Property {
        property_id: kind.to_string(),
        name: kind.to_string(),
        expression: "TRUE".to_string(),
        property_type: Some(kind.to_string()),
    }
}

#[test]
fn verifier_reports_deadlock_as_counterexample_and_clean_flow_as_verified() {
    let verifier = PetriVerifier::with_default_analyzer();
    let limits = VerificationLimits::default();

    let stuck = load_ir(&petri_fixture("stuck-state.ir.json"));
    let stuck_artifact = verifier
        .project(&stuck, &[property("deadlock")])
        .expect("projection succeeds");
    let stuck_reports = verifier
        .verify(&stuck_artifact, &limits)
        .expect("analysis succeeds");
    assert_eq!(stuck_reports.len(), 1);
    assert_eq!(
        stuck_reports[0].outcome,
        VerificationOutcome::CounterexampleFound,
        "a reachable deadlock must surface as a counterexample"
    );
    let counterexample = stuck_reports[0]
        .counterexample
        .as_deref()
        .expect("counterexample marking is recorded");
    assert!(
        counterexample.contains("place_STUCK"),
        "counterexample must name the deadlock marking: {counterexample}"
    );

    let clean = load_ir(&petri_fixture("reachable-flow.ir.json"));
    let clean_artifact = verifier
        .project(&clean, &[property("deadlock"), property("reachability")])
        .expect("projection succeeds");
    let clean_reports = verifier
        .verify(&clean_artifact, &limits)
        .expect("analysis succeeds");
    assert_eq!(clean_reports.len(), 2);
    for report in &clean_reports {
        assert_eq!(
            report.outcome,
            VerificationOutcome::Verified,
            "{} must be verified on the clean flow",
            report.property_id
        );
        assert!(
            report.tool_version.starts_with("abe-analysis-petri@"),
            "in-process analyzer version must be reported, got {}",
            report.tool_version
        );
    }

    let unreachable = load_ir(&petri_fixture("unreachable-state.ir.json"));
    let unreachable_artifact = verifier
        .project(&unreachable, &[property("reachability")])
        .expect("projection succeeds");
    let unreachable_reports = verifier
        .verify(&unreachable_artifact, &limits)
        .expect("analysis succeeds");
    assert_eq!(
        unreachable_reports[0].outcome,
        VerificationOutcome::CounterexampleFound
    );
    assert!(unreachable_reports[0]
        .counterexample
        .as_deref()
        .unwrap_or_default()
        .contains("place_ORPHAN"));
}

#[test]
fn verifier_maps_truncated_exploration_to_unknown_never_to_verified() {
    let verifier = PetriVerifier::new(PetriAnalyzer::with_limit(1));
    let limits = VerificationLimits {
        timeout_seconds: 0,
        memory_limit_mb: None,
        max_states: None,
    };
    let ir = load_ir(&tool_agent_ir());
    let artifact = verifier
        .project(&ir, &[property("reachability")])
        .expect("projection succeeds");

    let reports = verifier.verify(&artifact, &limits).expect("analysis runs");
    assert_eq!(
        reports[0].outcome,
        VerificationOutcome::Unknown,
        "bounded exploration must degrade to UNKNOWN, not to a pass"
    );
    assert!(!reports[0].is_verified());
    assert_eq!(reports[0].diagnostics.len(), 1);
    assert!(reports[0].diagnostics[0].message.contains("truncated"));
}

#[test]
fn verifier_reports_unsupported_property_types_explicitly() {
    let verifier = PetriVerifier::with_default_analyzer();
    let ir = load_ir(&tool_agent_ir());
    let artifact = verifier
        .project(&ir, &[property("liveness")])
        .expect("projection succeeds");
    let reports = verifier
        .verify(&artifact, &VerificationLimits::default())
        .expect("analysis runs");

    assert_eq!(reports[0].outcome, VerificationOutcome::Unsupported);
    assert_eq!(reports[0].diagnostics.len(), 1);
    assert!(reports[0].diagnostics[0].message.contains("not supported"));
}

#[test]
fn verifier_descriptor_declares_no_external_tool() {
    let descriptor = PetriVerifier::with_default_analyzer().descriptor();
    assert_eq!(descriptor.verifier_id, "petri");
    assert!(descriptor.external_tool.is_none());
    assert!(descriptor.external_tool_version.is_none());
    assert_eq!(descriptor.isolation, "in_process");
    assert_eq!(descriptor.resource_limits.max_states, Some(10_000));
}

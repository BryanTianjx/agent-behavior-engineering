//! Cross-model verification tests (ABE-ENG-001 §12.3 step 12, §12.4 POC-003/004/005).
//!
//! Cover artificially injected inconsistencies:
//! - POC-003:MSC missing a required response message → Cross-model detects incomplete interaction
//! - POC-004:SDL allowing an unauthorized state transition → Cross-model detects a violating path
//! - POC-005:BPMN activity not mapped to an IR Action → report the unmapped node and severity
//! - CV-009:Runtime Contract not covering IR states / transitions / prohibited behaviors
//!
//! Also cover the six rules added by ABE-CV-01 (CV-001 / CV-005 / CV-006 / CV-007 /
//! CV-008 / CV-010):each rule has a negative fixture (`fixtures/cross-model/`)
//! and expected diagnostics (`fixtures/expected-diagnostics/`), plus a positive case proving
//! that no error-level diagnostic is produced when models are consistent.
//!
//! Hard constraint: cross-model rules only judge mapping and coverage; they **do not** treat "model generation succeeded" as
//! "model verification passed"; when evidence is missing, this suite requires reporting an error rather than defaulting to a pass.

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

/// Fixture form for runtime events and evidence envelopes (consistent with the conformance layer's exported structure).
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

/// Expected diagnostic description (isomorphic to `crates/abe-validator/tests/fixture_matrix.rs`).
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

/// Assert that actual diagnostics include every expected diagnostic (extra diagnostics are allowed; a missing expected item fails).
fn assert_expected(actual: &[abe_diagnostics::Diagnostic], expected: &[ExpectedDiagnostic]) {
    assert!(
        !expected.is_empty(),
        "expected diagnostics must not be empty"
    );
    for item in expected {
        assert!(
            !item.element_refs.is_empty(),
            "expected diagnostic `{}` must declare an element location",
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
        assert!(
            found,
            "expected diagnostic {item:?} not found, actual diagnostics: {actual:#?}"
        );
    }
}

/// Assert that every diagnostic carries an element location (ABE-CV-01 acceptance criterion 2).
fn assert_all_located(diagnostics: &[abe_diagnostics::Diagnostic], context: &str) {
    assert!(
        !diagnostics.is_empty(),
        "{context}: the injected inconsistency must be detected (an empty report does not count as a pass)"
    );
    for diagnostic in diagnostics {
        assert!(
            !diagnostic.element_refs.is_empty(),
            "{context}: diagnostic `{}` is missing an element location",
            diagnostic.code
        );
        assert!(
            diagnostic.is_blocking(),
            "{context}: a cross-model inconsistency must be an error-level diagnostic"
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
// Existing rules: POC-003 / POC-004 / POC-005 / CV-009
// ------------------------------------------------------------------

#[test]
fn poc_003_missing_msc_response_is_detected() {
    let ir = load_ir("missing-msc-response.ir.json");
    let msc = parse_msc("missing-msc-response.msc");

    // Precondition: this MSC really lacks READ_RESULT (required by the IR's INT-001)
    assert!(
        !msc.messages.iter().any(|m| m.node.name == "READ_RESULT"),
        "the fixture must really lack the READ_RESULT message"
    );
    assert!(
        msc.messages.iter().any(|m| m.node.name == "READ_REQUEST"),
        "the fixture must keep READ_REQUEST (only one message is missing)"
    );

    let input = CrossModelInput {
        msc: Some(&msc),
        ..CrossModelInput::new(&ir)
    };
    let report = Cv003Rule.check(&input);

    assert!(
        report.iter().any(|d| d.code.to_string() == "ABE-CROSS-003"),
        "incomplete interaction must be detected, actual: {:?}",
        report
    );
    assert!(!report.is_empty());
    assert!(report.iter().all(|d| d.is_blocking()));
}

#[test]
fn poc_004_unauthorized_sdl_transition_is_detected() {
    let ir = load_ir("unauthorized-transition.ir.json");
    let sdl = parse_sdl("unauthorized-transition.sdl");

    // Precondition: this SDL really contains CREATED -> SUCCEEDED, which the IR does not authorize
    assert!(
        sdl.transitions
            .iter()
            .any(|t| t.source_state.as_str() == "CREATED" && t.target_state.as_str() == "SUCCEEDED"),
        "the fixture must really contain an unauthorized transition"
    );

    let input = CrossModelInput {
        sdl: Some(&sdl),
        ..CrossModelInput::new(&ir)
    };
    let report = Cv002Rule.check(&input);

    assert!(
        report.iter().any(|d| d.code.to_string() == "ABE-CROSS-002"),
        "SDL allowing an unauthorized transition must be detected, actual: {:?}",
        report
    );
}

#[test]
fn poc_005_unmapped_bpmn_activity_is_detected_with_severity() {
    let ir = load_ir("unmapped-bpmn-activity.ir.json");
    let bpmn = parse_bpmn("unmapped-bpmn-activity.bpmn");

    // Precondition: the parser really read the abe:irElementRef extension
    let mapped = bpmn
        .messages
        .iter()
        .find(|m| m.node.name == "validate_request")
        .expect("validate_request activity parsed");
    assert!(
        mapped.node.ir_element_ref.is_some(),
        "the parser must extract the abe:irElementRef extension"
    );

    // The unmapped activity
    let orphan = bpmn
        .messages
        .iter()
        .find(|m| m.node.name == "orphan_activity")
        .expect("orphan activity parsed");
    assert!(
        orphan.node.ir_element_ref.is_none(),
        "orphan_activity must not have an IR reference"
    );

    let input = CrossModelInput {
        bpmn: Some(&bpmn),
        ..CrossModelInput::new(&ir)
    };
    let report = Cv002Rule.check(&input);

    let diagnostic = report
        .iter()
        .find(|d| d.code.to_string() == "ABE-CROSS-002")
        .expect("the unmapped BPMN activity must be reported");
    assert!(
        diagnostic.is_blocking(),
        "an unmapped node must report severity"
    );
    assert!(
        diagnostic.message.contains("orphan_activity"),
        "the diagnostic must point out the unmapped node, actual: {}",
        diagnostic.message
    );
}

#[test]
fn cv_009_detects_contract_that_does_not_cover_ir() {
    let ir = load_ir("missing-msc-response.ir.json");
    // Construct an empty contract that does not cover all IR states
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
        "a contract not covering the IR must be detected, actual: {:?}",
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
    assert_eq!(ids.len(), 10, "all 10 CV rules must be evaluated: {ids:?}");
    for expected in [
        "CV-001", "CV-002", "CV-003", "CV-004", "CV-005", "CV-006", "CV-007", "CV-008", "CV-009",
        "CV-010",
    ] {
        assert!(
            ids.iter().any(|id| id == expected),
            "rule {expected} does not appear in the evaluated list: {ids:?}"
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

    assert_all_located(&diagnostics, "CV-001 negative");
    assert_eq!(
        diagnostics.len(),
        2,
        "only the \"uncovered\" and \"undeclared\" inconsistencies should be reported, actual: {diagnostics:#?}"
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
        "no error when task decomposition is covered and the unmapped activity is declared, actual: {diagnostics:#?}"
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

    assert_all_located(&diagnostics, "CV-005 negative");
    assert_expected(&diagnostics, &load_expected("cv005-petri-conflict.json"));
}

#[test]
fn cv_005_projection_of_consistent_ir_passes() {
    let ir = load_ir("missing-msc-response.ir.json");
    let net: PetriView = load_json("cv005-petri-consistent.petri.json");

    // Precondition: this fixture is a complete projection of the IR (one place per state)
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
        "a consistent Petri projection must not report errors, actual: {diagnostics:#?}"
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

    assert_all_located(&diagnostics, "CV-006 negative");
    assert_eq!(
        diagnostics.len(),
        4,
        "should report constraint violation, missing authorization, unexplainable result, and nonexistent action, actual: {diagnostics:#?}"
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
        "no error when the decision table is consistent with the constraints, actual: {diagnostics:#?}"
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

    assert_all_located(&diagnostics, "CV-007 negative");
    assert_eq!(
        diagnostics.len(),
        4,
        "should report out-of-sync digest, missing state, missing action, and untraceable invariant, actual: {diagnostics:#?}"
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
        "the TLA+ projection of the current IR must be traceable, actual: {diagnostics:#?}"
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

    assert_all_located(&diagnostics, "CV-008 negative");
    assert_eq!(
        diagnostics.len(),
        3,
        "should report missing clock assumption, inconsistent upper bound, and nonexistent reference, actual: {diagnostics:#?}"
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

    assert_all_located(&diagnostics, "CV-008 time-triggered transition");
    assert!(
        diagnostics.iter().any(|d| d
            .element_refs
            .contains(&"transition:TR-TIMEOUT".to_string())),
        "a time-triggered transition with no clock must be reported, actual: {diagnostics:#?}"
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
        "no error when timing constraint mapping is complete, actual: {diagnostics:#?}"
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

    assert_all_located(&diagnostics, "CV-010 negative");
    assert_eq!(
        diagnostics.len(),
        4,
        "should report broken event links and three unacceptable mandatory evidence items, actual: {diagnostics:#?}"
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
        "no error when evidence provenance, integrity, trust level and event correlation are all complete, actual: {diagnostics:#?}"
    );
}

#[test]
fn cv_010_missing_evidence_is_never_reported_as_success() {
    let ir = load_ir("missing-msc-response.ir.json");
    let input = CrossModelInput::new(&ir);

    let diagnostics = Cv010Rule.check(&input);

    assert_all_located(&diagnostics, "CV-010 missing evidence");
    assert_eq!(
        diagnostics.len(),
        ir.evidence_requirements.len(),
        "each missing mandatory evidence item must be reported separately, actual: {diagnostics:#?}"
    );
}

// ------------------------------------------------------------------
// Positive master gate: no error-level diagnostics when models are consistent
// ------------------------------------------------------------------

#[test]
fn the_consistent_example_passes_cross_model_checks() {
    // Reverse guarantee: a valid example must not produce error-level diagnostics when all views are consistent.
    let ir = load_ir("missing-msc-response.ir.json");
    // This interaction scenario references MSG-001 (READ_REQUEST) and MSG-002 (TOOL_RESULT),
    // so a "consistent" MSC view must contain both messages.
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
                    // In the IR this message is named READ_RESULT (not TOOL_RESULT)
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
        "no error-level diagnostic may be produced when models are consistent, actual: {:#?}",
        report.diagnostics
    );
    assert_eq!(report.rules_evaluated.len(), 10);
}

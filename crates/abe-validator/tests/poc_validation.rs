//! PoC verification acceptance tests (ABE-ENG-001 §12.4).
//!
//! Covers POC-001: a valid IR passes Schema + Semantic;
//! POC-002: an IR reference to a non-existent Actor / State must be rejected with an element location provided.

use abe_core::StableId;
use abe_diagnostics::DiagnosticCategory;
use abe_ir::CanonicalIrPackage;
use abe_validator::Validator;

const VALID_IR: &str = include_str!("../../../examples/tool-agent/canonical-ir.json");

#[test]
fn poc_001_valid_ir_passes_schema_and_semantic() {
    let ir: CanonicalIrPackage = serde_json::from_str(VALID_IR).expect("the shipped IR parses");
    let report = Validator::builtin().validate(&ir);
    assert!(
        report.passed(),
        "A valid IR must pass validation, actual diagnostics: {:?}",
        report.diagnostics()
    );
}

#[test]
fn poc_002_dangling_actor_reference_is_rejected_with_element_location() {
    let mut ir: CanonicalIrPackage = serde_json::from_str(VALID_IR).expect("the shipped IR parses");
    // Break reference integrity: point an action\'s actor to a non-existent Actor
    ir.actions[0].actor_ref = StableId::new("ghost_actor").expect("valid id syntax");

    let report = Validator::builtin().validate(&ir);
    assert!(!report.passed(), "A dangling reference must be rejected");

    let diagnostic = report
        .diagnostics()
        .into_iter()
        .find(|d| d.category == DiagnosticCategory::Semantic)
        .expect("a semantic diagnostic is produced");

    assert!(
        diagnostic
            .element_refs
            .iter()
            .any(|r| r == "actor:ghost_actor"),
        "The diagnostic must provide an element location, actual: {:?}",
        diagnostic.element_refs
    );
}

#[test]
fn poc_002_dangling_state_reference_is_rejected() {
    let mut ir: CanonicalIrPackage = serde_json::from_str(VALID_IR).expect("the shipped IR parses");
    ir.transitions[0].target_state = StableId::new("NO_SUCH_STATE").expect("valid id syntax");

    let report = Validator::builtin().validate(&ir);
    assert!(!report.passed());
    assert!(report
        .diagnostics()
        .iter()
        .any(|d| d.element_refs.iter().any(|r| r == "state:NO_SUCH_STATE")));
}

#[test]
fn terminal_state_with_outgoing_transition_is_rejected() {
    let mut ir: CanonicalIrPackage = serde_json::from_str(VALID_IR).expect("the shipped IR parses");
    // SUCCEEDED is a terminal state, yet an outgoing edge is added
    ir.transitions
        .push(abe_ir::transition::BehaviorTransition::new(
            StableId::new("TR-BAD").expect("valid id syntax"),
            StableId::new("SUCCEEDED").expect("valid id syntax"),
            StableId::new("READY").expect("valid id syntax"),
            abe_ir::transition::TransitionTrigger::Event("restart".into()),
        ));

    let report = Validator::builtin().validate(&ir);
    assert!(
        !report.passed(),
        "A terminal state must not have outgoing edges"
    );
}

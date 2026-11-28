//! PoC 验证验收测试（ABE-ENG-001 §12.4）。
//!
//! 覆盖 POC-001 合法 IR 通过 Schema + Semantic；
//! POC-002 IR 引用不存在的 Actor / State 必须被拒绝并给出元素定位。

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
        "合法 IR 必须通过验证，实际诊断：{:?}",
        report.diagnostics()
    );
}

#[test]
fn poc_002_dangling_actor_reference_is_rejected_with_element_location() {
    let mut ir: CanonicalIrPackage = serde_json::from_str(VALID_IR).expect("the shipped IR parses");
    // 破坏引用完整性：把某个动作的执行者指向不存在的 Actor
    ir.actions[0].actor_ref = StableId::new("ghost_actor").expect("valid id syntax");

    let report = Validator::builtin().validate(&ir);
    assert!(!report.passed(), "悬空引用必须被拒绝");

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
        "诊断必须给出元素定位，实际：{:?}",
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
    // SUCCEEDED 是终态，却新增一条出边
    ir.transitions
        .push(abe_ir::transition::BehaviorTransition::new(
            StableId::new("TR-BAD").expect("valid id syntax"),
            StableId::new("SUCCEEDED").expect("valid id syntax"),
            StableId::new("READY").expect("valid id syntax"),
            abe_ir::transition::TransitionTrigger::Event("restart".into()),
        ));

    let report = Validator::builtin().validate(&ir);
    assert!(!report.passed(), "终态不得有出边");
}

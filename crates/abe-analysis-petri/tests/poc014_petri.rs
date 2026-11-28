//! POC-014 集成测试：Petri Net 死锁与可达性分析（ABE-ENG-001 §12.4）。
//!
//! 覆盖两个方向：
//! - **死锁**：`fixtures/petri/mutual-wait.petri.json`（A/B 互等资源）与
//!   `fixtures/petri/stuck-state.ir.json`（投影后的非终态死路）；
//! - **可达性**：`fixtures/petri/reachable-flow.ir.json`（全部可达、正常结束）、
//!   `fixtures/petri/unreachable-state.ir.json`（存在不可达状态）与
//!   `examples/tool-agent/canonical-ir.json`（真实 PoC 模型）。
//!
//! 另含一条回归断言：**终态位置持有 token 且无出边不是死锁** —— 旧实现把这种
//! 位置当成死锁候选，会把「正常结束」误报为缺陷。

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
// 死锁方向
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
    // A 先完成、B 先完成两条路径都存在，因此终态标记可达 —— 死锁是**可能的**
    // 交错，而不是必然结果。分析器必须报出「存在死锁路径」，同时保留终态计数。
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

/// 回归：终态位置无出边是「正常结束」，不得报死锁（旧实现会误报）。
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
// 可达性方向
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
    // 事实：examples/tool-agent 的 IR 没有任何指向 CANCELLED 的转换，
    // 因此该状态在投影后不可达。这是示例模型的真实缺口（记录在
    // fixtures/petri/README.md），不是分析器缺陷。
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
// FormalVerifier 适配：反例 / UNKNOWN 的映射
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

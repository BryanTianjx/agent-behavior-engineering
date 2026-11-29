//! 行为符合性与可信保证可视化（ABE-VIS-001 §9 Phase 4）验收测试。
//!
//! 覆盖四条验收标准：
//! 1. 五种分析结果区分呈现，`Uncovered` 不在符合性四态里且独立承载；
//! 2. 覆盖率分母是 IR 模型元素总数，不是图形节点数；
//! 3. 安全视图的授权决策与执行事件关联（静态配置不产生决策）；
//! 4. 可信保证结论不会把 `UNKNOWN` / 缺证据升级为「通过」。
//!
//! 另外钉住行为回归（覆盖丢失 / 新增违规）与「无回归 ≠ 符合」。

use std::path::{Path, PathBuf};

use abe_conformance::{
    analyze, assurance_view, compare_executions, reconstruct_execution_timelines, security_view,
    AnalysisOutcome, AssuranceConclusion, AssuranceInputs, ConformanceEngine, ConformanceStatus,
    ExecutionTimeline, NoopToolExecutor, ReferenceRuntime, ReferenceRuntimeSource,
    RegressionVerdict, RuntimeEventCollector, RuntimeViewKind, ViolationKind,
};
use abe_contract::RuntimeContract;
use abe_core::{Digest, StableId};
use abe_evidence::EvidenceEnvelope;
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
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn collect(events: Vec<abe_conformance::RuntimeEvent>) -> Vec<abe_conformance::CollectedEvent> {
    let mut collector = RuntimeEventCollector::new();
    let mut source = events;
    collector.collect(&mut source);
    collector.into_collected()
}

/// 由事件与证据重建时间线（与 `abe trace` / `abe conformance` 同一条代码路径）。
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

/// 只有状态转换（没有派发）的执行：契约声明了 capability，但一次决策都不该产生。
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

/// 缺 capability 的派发被拒绝：拒绝本身是可观测事件。
fn denied_dispatch_timeline() -> ExecutionTimeline {
    let mut runtime = ReferenceRuntime::new(contract(), StableId::new("exec:denied").unwrap())
        .expect("contract declares an initial state");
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
        // TLA+ 投影不编码任何性质体（见 `UNENCODED_MODEL_DISCLOSURE`），
        // 因此该报告自述「仅为可追溯骨架」，`Verified` 不可能由此产生。
        properties_encoded: false,
        diagnostics: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// AC1：五种分析结果区分呈现，Uncovered 不在符合性四态里
// ---------------------------------------------------------------------------

/// `Uncovered` 不得出现在 `ConformanceReport.status` 的取值集合中。
///
/// 反证方向也钉住：序列化名称只有四个，且 `"UNCOVERED"` 解析不出任何态。
#[test]
fn uncovered_is_not_a_conformance_status_value() {
    assert_eq!(
        ConformanceStatus::all().len(),
        4,
        "符合性判定只有四态（ABE-ADR-009）"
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
        "`UNCOVERED` 不能被解析成符合性态 —— 覆盖度不是符合性"
    );

    // 五种分析结果都在，且只有四种映射到符合性态。
    assert_eq!(AnalysisOutcome::all().len(), 5);
    for outcome in AnalysisOutcome::all() {
        assert_eq!(
            AnalysisOutcome::parse(outcome.as_str()),
            Some(outcome),
            "机器可读名称必须可往返"
        );
    }
    assert_eq!(AnalysisOutcome::Uncovered.conformance_status(), None);
    assert!(!AnalysisOutcome::Uncovered.is_conformance_outcome());
    // 逐项结果的四种与四态的关系（ABE-VIS-001 §7.1）：
    // Conformant → CONFORMANT；Unexpected / Violated → NON_CONFORMANT；
    // Inconclusive → INCONCLUSIVE。`PARTIAL` 是**报告级**状态
    // 「行为在允许范围内、但证据/可观测性不完整」，没有对应的逐项结果 ——
    // 它由「Conformant 事实 + Inconclusive 缺口」组合表达（见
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
            "任何映射结果都必须是四态之一：{}",
            status.as_str()
        );
    }
    assert!(
        !mapped.contains(&ConformanceStatus::Partial),
        "PARTIAL 不是逐项分析结果，不能用单项事实伪造"
    );
}

/// 真实轨迹的五态分布：符合事实、覆盖缺口与违规各自落在自己的桶里。
#[test]
fn five_outcomes_are_presented_separately_on_a_real_trajectory() {
    let analysis = analyze(&ir(), &success_timeline());
    assert_eq!(analysis.conformance_status, ConformanceStatus::Conforming);

    let counts = analysis.outcome_counts();
    assert_eq!(counts.conformant, 7, "7 个事件都能定位到设计元素且未违规");
    assert_eq!(
        counts.uncovered, 8,
        "6/8 转换 + 6/8 状态 + 1/5 动作 = 8 个缺口"
    );
    assert_eq!(counts.unexpected, 0);
    assert_eq!(counts.violated, 0);
    assert_eq!(counts.inconclusive, 0);
    assert_eq!(counts.total(), 15);
    for outcome in AnalysisOutcome::all() {
        assert_eq!(analysis.count(outcome), counts.of(outcome));
    }
}

/// `PARTIAL` 是报告级状态：逐项事实是「Conformant + 一个 Inconclusive 缺口」，
/// 而不是把「部分符合」硬塞成一个逐项结果。
#[test]
fn partial_verdict_is_expressed_as_conformant_facts_plus_a_gap() {
    let timeline = timeline(
        fixture_events("missing-evidence"),
        &fixture_evidence("missing-evidence"),
    );
    assert_eq!(
        timeline.status(),
        ConformanceStatus::Partial,
        "缺强制证据只能得到 PARTIAL"
    );
    let analysis = analyze(&ir(), &timeline);
    assert_eq!(analysis.conformance_status, ConformanceStatus::Partial);
    assert!(
        analysis.count(AnalysisOutcome::Conformant) > 0,
        "行为本身在允许范围内，逐项事实仍是 conformant"
    );
    assert_eq!(analysis.count(AnalysisOutcome::Violated), 0);
    let inconclusive = analysis.findings_of(AnalysisOutcome::Inconclusive);
    assert!(
        inconclusive
            .iter()
            .any(|finding| finding.subject_ref == "conformance:report"),
        "证据缺口必须显式出现在 inconclusive 事实里：{inconclusive:?}"
    );
    assert!(
        inconclusive[0].detail.contains("PARTIAL"),
        "缺口事实必须说明报告级结论：{}",
        inconclusive[0].detail
    );
}

/// `Uncovered` 有独立承载：覆盖缺口在覆盖度视图里，不在符合性事实里。
#[test]
fn uncovered_has_an_independent_carrier() {
    let ir = ir();
    let analysis = analyze(&ir, &success_timeline());
    let coverage = &analysis.coverage;

    assert!(
        analysis.findings_of(AnalysisOutcome::Uncovered).is_empty(),
        "覆盖缺口不得伪装成符合性事实"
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
            // 指标顺序：states → transitions → actions（各指标内部按引用排序）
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
            "覆盖缺口的元素引用必须能在 IR 中定位：{}",
            gap.element_ref
        );
        assert!(!gap.detail.trim().is_empty(), "缺口必须说明缺什么");
    }

    // 设计 vs 运行对照的「未执行元素」与覆盖缺口同源，不得各算一套。
    let mut expected: Vec<String> = refs.iter().map(|r| (*r).to_string()).collect();
    expected.sort();
    assert_eq!(analysis.design_to_runtime.unexecuted_element_refs, expected);
}

// ---------------------------------------------------------------------------
// AC2：覆盖率分母来自 IR 模型元素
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

    // 口径与证据来源必须写在报告里，不能只靠文档。
    assert!(coverage
        .denominator_basis
        .contains("canonical IR model elements"));
    assert!(coverage
        .denominator_basis
        .contains("never a diagram node count"));
    assert!(coverage.counting_scope.contains("Rejected"));
    assert!(!coverage.evidence_source.trim().is_empty());
}

/// 反证：分母不是图形节点数。同一份 IR 的 flowchart 视图节点数明显更多。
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
        "视图必须真的有节点，否则本反证会退化为恒真"
    );
    assert!(
        diagram.nodes.len() > ir.transitions.len(),
        "flowchart 把状态、转换和动作都画成节点：{} 个节点 vs {} 个转换",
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
            "覆盖率分母不得等于图形节点数（指标 {}）",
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
        "分母只能是 IR 的模型元素总数"
    );
}

// ---------------------------------------------------------------------------
// AC3：授权决策与执行事件关联
// ---------------------------------------------------------------------------

#[test]
fn security_view_links_every_allowed_decision_to_its_execution_event() {
    let timeline = success_timeline();
    let view = security_view(&contract(), &timeline);

    assert_eq!(view.decisions.len(), 1, "成功轨迹只有一次派发");
    let decision = &view.decisions[0];
    assert!(decision.is_allowed());
    assert_eq!(decision.action_id.as_deref(), Some("dispatch_read_tool"));
    assert_eq!(decision.subject_ref, "action:dispatch_read_tool");
    assert_eq!(decision.decision_event_id, "e4");
    assert_eq!(decision.executed_event_id.as_deref(), Some("e4"));
    assert_eq!(decision.tool_call_id.as_deref(), Some("tc-1"));
    assert!(
        decision.has_execution_link(),
        "允许的决策必须关联到实际执行事件"
    );

    // 决策引用的事件必须真实存在于轨迹里，且就是工具调用事件。
    let entry = timeline
        .entries
        .iter()
        .find(|entry| entry.event_id() == decision.decision_event_id)
        .expect("decision event exists in the timeline");
    assert_eq!(
        entry.kind(),
        abe_conformance::RuntimeEventKind::ToolCall,
        "允许的决策由实际派发的工具调用事件作证"
    );

    // 静态依据只说明契约要求什么。
    assert_eq!(decision.basis.required_capabilities, vec!["tool.read"]);
    assert_eq!(decision.basis.allowed_in_states, vec!["WAITING_TOOL"]);
    assert!(decision.basis.state_restricted);
    assert!(decision.basis.declaration_note.contains("does not issue"));
    assert!(view.every_allowed_decision_has_an_execution_event());

    // 视图声明了无法表达的语义（不静默丢弃）。
    assert!(!view.known_semantic_losses.is_empty());
    assert!(view.violations.is_empty());
}

/// 静态权限配置**不产生**决策：契约声明了 capability，但没有派发就没有决策。
#[test]
fn security_view_never_derives_decisions_from_static_policy() {
    let contract = contract();
    assert!(
        !contract.capability_requirements.is_empty(),
        "契约必须真的声明了 capability，否则本测试无意义"
    );
    assert!(
        !contract.allowed_actions.is_empty(),
        "契约必须真的声明了动作"
    );

    let timeline = transition_only_timeline();
    assert!(timeline
        .entries
        .iter()
        .all(|entry| entry.kind() != abe_conformance::RuntimeEventKind::ToolCall));
    let view = security_view(&contract, &timeline);
    assert!(
        view.decisions.is_empty(),
        "没有执行事件就没有授权决策：静态配置不是授权证据"
    );
    assert!(view.every_allowed_decision_has_an_execution_event());
}

/// 拒绝的决策关联到拒绝事件本身；没有执行事件是事实，不是缺失。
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
    assert_eq!(decision.basis.required_capabilities, vec!["tool.read"]);
    let detail = decision.detail.as_deref().unwrap_or_default();
    assert!(
        detail.contains("requires the capability `tool.read`"),
        "拒绝说明必须来自拒绝事件本身，实际：{detail}"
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

    assert_eq!(view.violations.len(), 1, "违规与符合性判定一一对应");
    let violation = &view.violations[0];
    assert_eq!(violation.kind, ViolationKind::UnauthorizedTransition);
    assert_eq!(violation.event_id.as_deref(), Some("e8"));
    assert!(violation.detail.contains("CREATED"));
    assert_eq!(
        violation.subject_ref, "state:CREATED",
        "违规主体取判定给出的元素引用"
    );
}

// ---------------------------------------------------------------------------
// AC4（保证侧）：UNKNOWN / 缺证据不得映射为通过
// ---------------------------------------------------------------------------

fn assurance_of(
    timeline: &ExecutionTimeline,
    evidence: &[EvidenceEnvelope],
    reports: &[VerificationReport],
    payloads: bool,
) -> abe_conformance::AssuranceView {
    let contract = contract();
    assurance_view(AssuranceInputs {
        contract: &contract,
        timeline,
        evidence,
        formal_reports: reports,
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
        assert!(!view.formal_checks[0].passed, "{outcome:?} 不是通过");
        assert_eq!(
            view.conclusion,
            AssuranceConclusion::InsufficientEvidence,
            "{outcome:?} 只能落到证据不足"
        );
        assert!(!view.conclusion.is_supported());
        assert!(
            view.evidence_gaps
                .iter()
                .any(|gap| gap.contains("not a pass")),
            "必须说明结论为什么不是通过：{:?}",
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

    assert!(view.formal_checks[0].passed, "报告结论本身是 VERIFIED");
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
    let evidence = fixture_evidence("success");
    let reports = vec![formal_report(VerificationOutcome::Verified, true)];
    let view = assurance_of(&timeline, &evidence, &reports, true);

    assert_eq!(view.conformance_status, ConformanceStatus::Conforming);
    assert_eq!(view.requirements.len(), 3);
    assert!(
        view.requirements.iter().all(|item| item.satisfied),
        "成功的证据集必须满足全部证据要求：{:?}",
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
        "证据必须关联到实际执行事件"
    );
    assert_eq!(view.conclusion, AssuranceConclusion::Supported);
    assert!(view.contradictions.is_empty() && view.evidence_gaps.is_empty());
}

/// 缺证据时不得判定成功（`ABE-ENG-001 §8.3`）。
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
        "结论不是 supported 时必须列出缺口"
    );
    assert!(
        !view.known_semantic_losses.is_empty(),
        "视图必须声明无法表达的语义"
    );
}

// ---------------------------------------------------------------------------
// 行为回归与偏差分析
// ---------------------------------------------------------------------------

#[test]
fn regression_detects_lost_coverage() {
    let ir = ir();
    let baseline = success_timeline();
    // 只保留前三个事件：后三段转换与两个状态不再被执行。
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
        "丢失的覆盖必须逐元素列出：{:?}",
        report.lost_coverage
    );
    assert!(report
        .lost_coverage
        .contains(&"state:COMPLETING".to_string()));
    assert!(report.newly_covered.is_empty(), "截断轨迹不会带来新覆盖");
    assert!(!report.known_semantic_losses.is_empty());
}

/// 「无回归」不等于「符合」：同一条违规轨迹自己跟自己比，没有回归但结论是不符合。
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
        "无回归只说明两次执行之间没有变化，符合性要单独读"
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
    assert!(!report.is_regression(), "没有可比数据不是回归");
}

// ---------------------------------------------------------------------------
// 一致性与确定性
// ---------------------------------------------------------------------------

/// 五类事实不得与既有符合性结论矛盾（视图只搬运结论，不另判一套）。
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
                "{name}: CONFORMANT 轨迹不得出现 violated 事实"
            );
            assert!(!analysis.findings_of(AnalysisOutcome::Conformant).is_empty());
        }
        if analysis.conformance_status == ConformanceStatus::NonConforming {
            assert!(
                !analysis.findings_of(AnalysisOutcome::Violated).is_empty(),
                "{name}: NON_CONFORMANT 轨迹必须有 violated 事实"
            );
            // 未违规的事件仍然可以逐项判为 conformant —— 报告级结论由违规事件决定，
            // 但违规事件本身不得同时被标成 conformant。
            let violated_events: Vec<&str> = timeline
                .violations()
                .iter()
                .filter_map(|violation| violation.event_id.as_deref())
                .collect();
            assert!(!violated_events.is_empty(), "{name}: 违规必须带事件标识");
            for finding in analysis.findings_of(AnalysisOutcome::Conformant) {
                if let Some(event_id) = finding.event_id.as_deref() {
                    assert!(
                        !violated_events.contains(&event_id),
                        "{name}: 违规事件 {event_id} 不得同时被标成 conformant"
                    );
                }
            }
        }
        assert!(
            !analysis.design_to_runtime.known_semantic_losses.is_empty(),
            "{name}: 对照视图必须声明语义损失"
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

    // 序列化名称必须能回读（视图是机器可读产物）。
    let parsed: abe_conformance::BehaviorAnalysis =
        serde_json::from_str(&serde_json::to_string(&first).unwrap()).expect("round trip");
    assert_eq!(parsed, first);
}

#[test]
fn runtime_view_kinds_are_unaffected_by_phase_four() {
    // Phase 3 的视图枚举未被 Phase 4 改动（回归护栏）。
    assert_eq!(RuntimeViewKind::all().len(), 5);
}

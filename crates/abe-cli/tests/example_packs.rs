//! E6 示例包验收测试（ABE-IMPL-001 §3 场景 B / C）。
//!
//! 覆盖：
//! - `examples/research-agent`：分解研究任务、并行检索、汇总、冲突处理；
//! - `examples/durable-toolcall`：外部调用后进程崩溃，恢复时识别 `UNKNOWN_OUTCOME` 并对账。
//!
//! 断言全部基于仓内真实文件：Canonical IR、requirements、轨迹 fixture 与载荷。
//! 轨迹 fixture 通过 `compile` 从 IR 生成的 Runtime Contract 做符合性检查，
//! 结论按 `abe-conformance` 的四态判定，不在此处另造一套语义。

use std::path::{Path, PathBuf};

use abe_compiler::{CompilationGate, Compiler};
use abe_conformance::{
    ConformanceEngine, ConformanceReport, ConformanceStatus, DirectoryPayloadRepository,
    RuntimeEvent, RuntimeEventKind,
};
use abe_contract::{RuntimeCompatibility, RuntimeContract};
use abe_core::Version;
use abe_domain::{RetryClass, StateKind};
use abe_evidence::EvidenceEnvelope;
use abe_ir::CanonicalIrPackage;
use abe_schema::SchemaValidator;
use abe_validator::Validator;

/// 场景 B / C 的示例目录名（位于 `examples/` 下）。
const EXAMPLES: &[&str] = &["research-agent", "durable-toolcall"];

/// 每个示例都必须提供的轨迹分类。
const REQUIRED_FIXTURE_CASES: &[&str] = &["success", "unknown-outcome"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn example_dir(example: &str) -> PathBuf {
    repo_root().join("examples").join(example)
}

fn read_example_ir(example: &str) -> String {
    let path = example_dir(example).join("canonical-ir.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: canonical-ir.json must be readable: {e}",
            path.display()
        )
    })
}

fn load_ir(example: &str) -> CanonicalIrPackage {
    let raw = read_example_ir(example);
    CanonicalIrPackage::from_json(&raw)
        .unwrap_or_else(|e| panic!("{example}: canonical-ir.json must parse as Canonical IR: {e}"))
}

/// 与 `abe validate` 同一条路径：结构（schema）+ 语义（abe-validator）诊断。
fn validate_example(example: &str) -> Vec<abe_diagnostics::Diagnostic> {
    let raw = read_example_ir(example);
    let instance: serde_json::Value = serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("{example}: canonical-ir.json must be valid JSON: {e}"));

    let schema_raw = std::fs::read_to_string(
        repo_root().join("schemas/canonical-ir/v0.1/canonical-ir.schema.json"),
    )
    .expect("the canonical IR schema ships with the repository");
    let schema: serde_json::Value =
        serde_json::from_str(&schema_raw).expect("the shipped schema is valid JSON");
    let mut diagnostics = SchemaValidator::new("canonical-ir/v0.1", schema)
        .validate(&instance)
        .diagnostics;

    let ir = CanonicalIrPackage::from_json(&raw)
        .unwrap_or_else(|e| panic!("{example}: canonical-ir.json must parse as Canonical IR: {e}"));
    diagnostics.extend(Validator::builtin().validate(&ir).diagnostics());
    diagnostics
}

/// 用与 `abe compile` 相同的门禁把 IR 编译成 Runtime Contract。
fn compiled_contract(ir: &CanonicalIrPackage) -> RuntimeContract {
    let compiler = Compiler::new(
        CompilationGate::default(),
        "0.1.0",
        Version::new(0, 1, 0),
        RuntimeCompatibility {
            runtime_id: "reference-runtime".to_string(),
            min_contract_version: Version::new(0, 1, 0),
            max_contract_version: Version::new(0, 1, 0),
            enforced_features: vec![
                "state_machine".to_string(),
                "action_authorization".to_string(),
                "capability_check".to_string(),
            ],
            declared_unenforced_features: Vec::new(),
        },
    );
    let result = compiler.compile(ir, Some(true), &[]);
    assert_eq!(
        result.gate_decision,
        abe_compiler::GateDecision::Allow,
        "the example IR must pass the compilation gate: {:?}",
        result.gate_reasons
    );
    result
        .contract
        .expect("a gate-approved compilation must yield a Runtime Contract")
}

fn fixture_dir(example: &str, case: &str) -> PathBuf {
    example_dir(example).join("fixtures").join(case)
}

fn load_events(example: &str, case: &str) -> Vec<RuntimeEvent> {
    let path = fixture_dir(example, case).join("events.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: events.json must be readable: {e}", path.display()));
    serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("{}: events.json must parse: {e}", path.display()))
}

fn load_evidence(example: &str, case: &str) -> Vec<EvidenceEnvelope> {
    let path = fixture_dir(example, case).join("evidence.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: evidence.json must be readable: {e}", path.display()));
    serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("{}: evidence.json must parse: {e}", path.display()))
}

/// 对一个轨迹 fixture 执行符合性检查（含载荷摘要重算）。
fn check_trajectory(example: &str, case: &str) -> ConformanceReport {
    let ir = load_ir(example);
    let contract = compiled_contract(&ir);
    let events = load_events(example, case);
    let evidence = load_evidence(example, case);
    let payloads = DirectoryPayloadRepository::new(fixture_dir(example, case));
    ConformanceEngine::new().check_with_payloads(&contract, &events, &evidence, &payloads)
}

/// 载荷提供后摘要必须被真的重算：`assurance_note` 不得再带 `NOT re-verified`。
fn assert_payloads_were_verified(case: &str, report: &ConformanceReport) {
    let note = report.assurance_note.as_deref().unwrap_or_default();
    assert!(
        !note.contains("NOT re-verified"),
        "{case}: the fixture payloads must be present so integrity can be re-verified, note was `{note}`"
    );
}

fn action_events<'a>(events: &'a [RuntimeEvent], action_id: &str) -> Vec<&'a RuntimeEvent> {
    events
        .iter()
        .filter(|event| {
            matches!(
                event.kind,
                RuntimeEventKind::ToolCall | RuntimeEventKind::ActionDispatched
            ) && event.action_id.as_ref().map(|id| id.as_str()) == Some(action_id)
        })
        .collect()
}

#[test]
fn every_example_passes_schema_and_semantic_validation() {
    for example in EXAMPLES {
        let diagnostics = validate_example(example);
        let rendered: Vec<String> = diagnostics
            .iter()
            .map(|d| format!("{:?} {}: {}", d.severity, d.code, d.message))
            .collect();
        assert!(
            diagnostics.is_empty(),
            "{example}: expected 0 diagnostics from schema + semantic validation, got {}: {rendered:?}",
            diagnostics.len()
        );
    }
}

#[test]
fn every_example_ships_success_and_unknown_outcome_fixtures() {
    for example in EXAMPLES {
        let fixtures = example_dir(example).join("fixtures");
        let mut cases: Vec<String> = std::fs::read_dir(&fixtures)
            .unwrap_or_else(|e| {
                panic!("{}: fixtures directory must exist: {e}", fixtures.display())
            })
            .map(|entry| entry.expect("fixture entry readable").path())
            .filter(|path| path.is_dir())
            .map(|path| {
                path.file_name()
                    .expect("fixture dir has a name")
                    .to_string_lossy()
                    .to_string()
            })
            .collect();
        cases.sort();

        for required in REQUIRED_FIXTURE_CASES {
            assert!(
                cases.iter().any(|case| case == required),
                "{example}: fixtures must contain a `{required}` case, found {cases:?}"
            );
        }

        for case in &cases {
            let events = load_events(example, case);
            let evidence = load_evidence(example, case);
            assert!(
                !events.is_empty(),
                "{example}/{case}: events.json must not be empty"
            );
            assert!(
                !evidence.is_empty(),
                "{example}/{case}: evidence.json must not be empty"
            );
            for event in &events {
                assert!(
                    !event.behavior_element_refs.is_empty(),
                    "{example}/{case}: every event must link back to IR elements (event `{}`)",
                    event.event_id
                );
            }
            for envelope in &evidence {
                assert!(
                    !envelope.payload_ref.is_empty(),
                    "{example}/{case}: every evidence envelope must ship a payload_ref (`{}`)",
                    envelope.evidence_id
                );
                assert!(
                    fixture_dir(example, case)
                        .join(&envelope.payload_ref)
                        .is_file(),
                    "{example}/{case}: payload `{}` must exist on disk",
                    envelope.payload_ref
                );
            }
        }
    }
}

#[test]
fn research_agent_example_decomposes_searches_in_parallel_and_handles_conflicts() {
    let ir = load_ir("research-agent");

    for action in [
        "decompose_task",
        "dispatch_search_primary",
        "dispatch_search_secondary",
        "aggregate_findings",
        "resolve_conflict",
        "publish_report",
    ] {
        assert!(
            ir.action(action).is_some(),
            "scenario B must declare the `{action}` action"
        );
    }

    // 并行检索：DECOMPOSING 同时分叉到两条检索分支。
    let branches: Vec<&str> = ir
        .transitions
        .iter()
        .filter(|t| t.source_state.as_str() == "DECOMPOSING")
        .map(|t| t.target_state.as_str())
        .collect();
    assert!(
        branches.contains(&"SEARCHING_PRIMARY") && branches.contains(&"SEARCHING_SECONDARY"),
        "the decomposition state must fork into both retrieval branches, got {branches:?}"
    );

    // 汇总：两条分支都汇合到 AGGREGATING。
    for branch in ["SEARCHING_PRIMARY", "SEARCHING_SECONDARY"] {
        assert!(
            ir.transitions
                .iter()
                .any(|t| t.source_state.as_str() == branch
                    && t.target_state.as_str() == "AGGREGATING"),
            "retrieval branch `{branch}` must converge into AGGREGATING"
        );
    }

    // 冲突处理：汇总后必须能进入等待态 CONFLICT_REVIEW，再据此决定是否发布。
    assert!(
        ir.state("CONFLICT_REVIEW")
            .map(|state| state.kind == StateKind::Waiting)
            .unwrap_or(false),
        "conflict handling requires a CONFLICT_REVIEW waiting state"
    );
    assert!(
        ir.transitions
            .iter()
            .any(|t| t.source_state.as_str() == "AGGREGATING"
                && t.target_state.as_str() == "CONFLICT_REVIEW"),
        "AGGREGATING must be able to escalate to CONFLICT_REVIEW"
    );
    assert!(
        ir.transitions
            .iter()
            .any(|t| t.source_state.as_str() == "CONFLICT_REVIEW"
                && t.target_state.as_str() == "PUBLISHING"),
        "CONFLICT_REVIEW must gate publishing until the conflict is resolved"
    );
    assert!(
        ir.evidence_requirement("EV-CONFLICT").is_some(),
        "conflict resolution must bind a human approval evidence requirement"
    );

    // 交互场景：并行检索与冲突决议各一个。
    let interactions: Vec<&str> = ir
        .interactions
        .iter()
        .map(|i| i.interaction_id.as_str())
        .collect();
    assert!(
        interactions.len() >= 2 && interactions.contains(&"INT-R2"),
        "scenario B must model the parallel retrieval and the conflict decision interactions, got {interactions:?}"
    );
}

#[test]
fn durable_toolcall_declares_unknown_outcome_without_automatic_retry() {
    let ir = load_ir("durable-toolcall");

    let dispatch = ir
        .action("invoke_external_system")
        .expect("the external call action must exist");
    assert_eq!(
        dispatch.retry_class,
        RetryClass::UnknownOutcome,
        "the external call must be classified as unknown_outcome (P4)"
    );
    let on_timeout = dispatch
        .timeout_policy
        .as_ref()
        .and_then(|policy| policy.on_timeout.as_deref())
        .expect("the external call must declare a timeout policy");
    assert!(
        on_timeout.to_lowercase().contains("never retry"),
        "the timeout policy must forbid automatic retry, got `{on_timeout}`"
    );

    // 重新派发只能在 RECONCILING 之后发生（由对账驱动，而不是自动重试）。
    let redispatch = ir
        .action("redispatch_with_idempotency_key")
        .expect("a reconciliation-driven redispatch action must exist");
    assert_eq!(
        redispatch.retry_class,
        RetryClass::IdempotentOnly,
        "redispatch must require an idempotency key"
    );
    let redispatch_sources: Vec<&str> = ir
        .transitions
        .iter()
        .filter(|t| {
            t.action_refs
                .iter()
                .any(|r| r.id() == "redispatch_with_idempotency_key")
        })
        .map(|t| t.source_state.as_str())
        .collect();
    assert_eq!(
        redispatch_sources,
        vec!["RECONCILING"],
        "redispatch may only be triggered from the reconciliation state"
    );

    // 分类必须传到 Runtime Contract，而不是停留在 IR 里。
    let contract = compiled_contract(&ir);
    let policy = contract
        .retry_and_timeout_policies
        .iter()
        .find(|p| p.action_id.as_str() == "invoke_external_system")
        .expect("the contract must carry a retry policy for the external call");
    assert_eq!(
        policy.retry_class, "unknown_outcome",
        "the Runtime Contract must propagate the unknown_outcome classification"
    );

    // P4 必须作为不变量写进模型，而不是只靠字段约定。
    let p4 = ir
        .constraints
        .iter()
        .find(|c| c.constraint_id.as_str() == "CON-D1")
        .expect("P4 must be recorded as an IR invariant");
    assert!(
        p4.expression
            .to_lowercase()
            .contains("no automatic redispatch"),
        "P4 invariant must forbid automatic redispatch, got `{}`",
        p4.expression
    );
}

#[test]
fn durable_toolcall_success_trajectory_conforms() {
    let report = check_trajectory("durable-toolcall", "success");
    assert_eq!(
        report.status,
        ConformanceStatus::Conforming,
        "a completed call with external confirmation must conform: {:?}",
        report.diagnostics
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert_payloads_were_verified("durable-toolcall/success", &report);
}

#[test]
fn durable_toolcall_unknown_outcome_is_not_conforming_and_is_not_retried() {
    let report = check_trajectory("durable-toolcall", "unknown-outcome");
    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "an UNKNOWN_OUTCOME trajectory may only be PARTIAL: {:?}",
        report.diagnostics
    );
    assert!(
        report.violations.is_empty(),
        "the recovery trajectory stays within the allowed behaviour: {:?}",
        report.violations
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-CONF-010"
                && d.message.contains("EV-EXTERNAL-RESULT")),
        "the missing external confirmation must be reported as unmet mandatory evidence: {:?}",
        report.diagnostics
    );

    let events = load_events("durable-toolcall", "unknown-outcome");
    assert_eq!(
        action_events(&events, "invoke_external_system").len(),
        1,
        "P4: UNKNOWN_OUTCOME must not be retried automatically"
    );
    assert!(
        action_events(&events, "redispatch_with_idempotency_key").is_empty(),
        "P4: no redispatch may happen before reconciliation completes"
    );
    assert!(
        events
            .iter()
            .any(|e| e.target_state.as_ref().map(|s| s.as_str()) == Some("RECONCILING")),
        "crash recovery must enter reconciliation instead of retrying"
    );
    assert_payloads_were_verified("durable-toolcall/unknown-outcome", &report);
}

#[test]
fn research_agent_success_trajectory_conforms() {
    let report = check_trajectory("research-agent", "success");
    assert_eq!(
        report.status,
        ConformanceStatus::Conforming,
        "two corroborating sources plus aggregation evidence must conform: {:?}",
        report.diagnostics
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert_payloads_were_verified("research-agent/success", &report);
}

#[test]
fn research_agent_conflict_trajectory_conforms() {
    let report = check_trajectory("research-agent", "conflict");
    assert_eq!(
        report.status,
        ConformanceStatus::Conforming,
        "a conflict resolved by explicit human approval must conform: {:?}",
        report.diagnostics
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert_eq!(
        report.checked_evidence, 4,
        "the conflict trajectory must carry the human approval evidence as well"
    );
    let events = load_events("research-agent", "conflict");
    assert!(
        events
            .iter()
            .any(|e| e.target_state.as_ref().map(|s| s.as_str()) == Some("CONFLICT_REVIEW")),
        "the conflict trajectory must pass through CONFLICT_REVIEW"
    );
    assert_payloads_were_verified("research-agent/conflict", &report);
}

#[test]
fn research_agent_unknown_outcome_branch_is_not_conforming() {
    let report = check_trajectory("research-agent", "unknown-outcome");
    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "a trajectory with an unknown retrieval branch must not be fully conforming: {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-CONF-010"
                && d.message.contains("EV-SOURCES-SECONDARY")),
        "the unknown branch must surface as unmet mandatory evidence: {:?}",
        report.diagnostics
    );

    let events = load_events("research-agent", "unknown-outcome");
    assert_eq!(
        action_events(&events, "dispatch_search_secondary").len(),
        1,
        "P4: an UNKNOWN_OUTCOME branch must not be retried automatically"
    );
    assert_payloads_were_verified("research-agent/unknown-outcome", &report);
}

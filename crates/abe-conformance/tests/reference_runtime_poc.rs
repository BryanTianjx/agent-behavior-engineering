//! 参考 Runtime 端到端验收测试（ABE-ENG-001 §12.3 步骤 14、§12.4 POC-006/007）。
//!
//! 关键区别于契约比对测试：这里验证的是**运行时真的拒绝了**非法动作，
//! 而不是「事后发现轨迹不符」。拒绝必须发生在派发之前，
//! 并且拒绝本身必须留下可观测证据。

use abe_conformance::{
    ConformanceEngine, ConformanceStatus, DispatchDecision, NoopToolExecutor, ReferenceRuntime,
    RejectionReason, RuntimeEventKind,
};
use abe_contract::RuntimeContract;
use abe_core::StableId;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn contract() -> RuntimeContract {
    let path = repo_root().join("examples/tool-agent/generated/tool-agent.contract.json");
    let raw = std::fs::read_to_string(&path).expect("contract fixture readable");
    serde_json::from_str(&raw).expect("contract fixture parses")
}

fn runtime() -> ReferenceRuntime {
    ReferenceRuntime::new(contract(), StableId::new("exec:poc").expect("valid"))
        .expect("contract declares an initial state")
}

/// 走到 `WAITING_TOOL` 状态。
fn drive_to_waiting_tool(runtime: &mut ReferenceRuntime) {
    // CREATED -> READY -> RUNNING -> WAITING_TOOL
    for target in ["READY", "RUNNING", "WAITING_TOOL"] {
        let decision = runtime.transition(&StableId::new(target).expect("valid"));
        assert!(
            decision.is_allowed(),
            "transition to {target} should be allowed by the contract"
        );
    }
}

#[test]
fn poc_006_runtime_rejects_dispatch_without_capability() {
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);

    // 故意不授予 capability
    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );

    match &decision {
        DispatchDecision::Reject { reason, .. } => {
            assert_eq!(*reason, RejectionReason::MissingCapability);
        }
        DispatchDecision::Allow => panic!("缺少 capability 时必须拒绝派发"),
    }

    // 拒绝必须被记录为可观测事件
    let rejections = runtime
        .events()
        .iter()
        .filter(|e| e.kind == RuntimeEventKind::ActionRejected)
        .count();
    assert_eq!(rejections, 1, "拒绝必须留下可观测事件");

    // 拒绝时不得产生工具结果证据
    assert!(runtime.evidence().is_empty(), "被拒绝的派发不得产生证据");

    // 没有 ToolCall 事件被发出
    assert!(
        !runtime
            .events()
            .iter()
            .any(|e| e.kind == RuntimeEventKind::ToolCall),
        "被拒绝的派发不得产生 ToolCall 事件"
    );
}

#[test]
fn poc_007_runtime_rejects_toolcall_in_illegal_state() {
    let mut runtime = runtime();
    // 仍在 CREATED 状态 —— 此时不允许 dispatch_read_tool
    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );

    match &decision {
        DispatchDecision::Reject { reason, message } => {
            assert_eq!(*reason, RejectionReason::ActionNotAllowedInState);
            assert!(
                message.contains("CREATED"),
                "拒绝消息必须指明当前状态，实际：{message}"
            );
        }
        DispatchDecision::Allow => panic!("非法状态下必须拒绝派发"),
    }
}

#[test]
fn granting_capability_unblocks_the_dispatch() {
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    runtime.grant_capability("tool.read", None);

    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );
    assert!(decision.is_allowed(), "具备 capability 时必须允许派发");

    // 派发成功必须产生 ToolCall 事件与工具结果证据
    assert!(runtime
        .events()
        .iter()
        .any(|e| e.kind == RuntimeEventKind::ToolCall));
    assert_eq!(runtime.evidence().len(), 1);
}

#[test]
fn revoking_capability_re_blocks_the_dispatch() {
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    runtime.grant_capability("tool.read", None);
    runtime.revoke_capability("tool.read");

    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );
    assert!(
        matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::MissingCapability,
                ..
            }
        ),
        "撤销 capability 后必须拒绝派发"
    );
}

#[test]
fn runtime_rejects_transitions_not_allowed_by_the_contract() {
    let mut runtime = runtime();
    // CREATED -> SUCCEEDED 未被契约允许
    let decision = runtime.transition(&StableId::new("SUCCEEDED").expect("valid"));
    assert!(
        matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::TransitionNotAllowed,
                ..
            }
        ),
        "未授权的转换必须被拒绝"
    );
    // 状态必须保持不变
    assert_eq!(runtime.current_state().as_str(), "CREATED");
}

#[test]
fn runtime_generated_events_are_conformant_against_the_contract() {
    // 端到端闭环：Runtime 产出的轨迹经 Conformance Engine 检查应为 CONFORMANT
    //
    // 注意：契约要求三项强制证据（EV-CAP / EV-TOOLRESULT / EV-ACCEPT），
    // 因此必须走完整流程并产出全部证据，否则结论只能是 PARTIAL ——
    // 这正是「缺少必需证据时不得判定为完整符合」的要求。
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    runtime.grant_capability("tool.read", None);

    // authorize_read_tool 的 capability 观测证据（EV-CAP）
    runtime.record_runtime_evidence(
        abe_evidence::EvidenceType::RuntimeObservation,
        Some("authorize_read_tool"),
    );

    // 派发只读工具（产生 tool_result 证据 EV-TOOLRESULT）
    runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );

    // 验收观测证据（EV-ACCEPT）
    runtime.record_runtime_evidence(
        abe_evidence::EvidenceType::RuntimeObservation,
        Some("evaluate_acceptance"),
    );

    let report = ConformanceEngine::new().check(&contract(), runtime.events(), runtime.evidence());
    assert_eq!(
        report.status,
        ConformanceStatus::Conforming,
        "Runtime 自身产出的完整轨迹必须符合契约，实际诊断：{:?}",
        report.diagnostics
    );
}

#[test]
fn missing_mandatory_evidence_yields_partial_not_conformant() {
    // 反向保证：证据不全时不得判定为完全符合
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    runtime.grant_capability("tool.read", None);
    runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );

    let report = ConformanceEngine::new().check(&contract(), runtime.events(), runtime.evidence());
    assert_ne!(
        report.status,
        ConformanceStatus::Conforming,
        "缺少强制证据时不得判定为完全符合"
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code.to_string() == "ABE-CONF-010"));
}

#[test]
fn rejection_events_are_recorded_with_element_references() {
    let mut runtime = runtime();
    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );
    assert!(!decision.is_allowed());

    let rejection = runtime
        .events()
        .iter()
        .find(|e| e.kind == RuntimeEventKind::ActionRejected)
        .expect("rejection event recorded");
    assert!(
        rejection
            .behavior_element_refs
            .iter()
            .any(|r| r.starts_with("rejection:")),
        "拒绝事件必须带原因引用，实际：{:?}",
        rejection.behavior_element_refs
    );
    assert!(
        rejection
            .behavior_element_refs
            .iter()
            .any(|r| r == "action:dispatch_read_tool"),
        "拒绝事件必须指向被拒动作，实际：{:?}",
        rejection.behavior_element_refs
    );
}

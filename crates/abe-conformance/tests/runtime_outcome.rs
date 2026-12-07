//! Runtime outcome semantics tests (ABE-AUD-003 R1.0, AUD3-F06 / Issue #49).
//!
//! Verifies that the Reference Runtime distinguishes distinct execution outcomes
//! (`NotStarted`, `Started`, `Succeeded`, `FailedNoEffect`, `Indeterminate`) and
//! that denials, capability denials, pre-side-effect failures and lost responses
//! are recorded faithfully — executor call counts and side-effect counts agree.

use abe_conformance::{
    AdapterDecision, DispatchDecision, ExecutionOutcome, NoopAdapter, NoopToolExecutor,
    RejectionReason, ReferenceRuntime, RuntimeAdapter,
};
use abe_contract::RuntimeContract;
use abe_core::StableId;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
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

/// Runtime with an always-healthy, always-allow adapter.
fn runtime() -> ReferenceRuntime {
    let mut rt = ReferenceRuntime::new(contract(), StableId::new("exec:outcome").expect("valid"))
        .expect("contract declares an initial state");
    rt.set_adapter(Box::new(NoopAdapter {
        decision: AdapterDecision::Allow,
        healthy: true,
    }));
    rt
}

/// Advances to the `WAITING_TOOL` state so tool dispatch is permitted.
fn drive_to_waiting_tool(runtime: &mut ReferenceRuntime) {
    for target in ["READY", "RUNNING", "WAITING_TOOL"] {
        let decision = runtime.transition(&StableId::new(target).expect("valid"));
        assert!(
            decision.is_allowed(),
            "transition to {target} should be allowed by the contract"
        );
    }
}

/// Grant the `tool.read` capability required by `dispatch_read_tool`.
fn grant_read_capability(runtime: &mut ReferenceRuntime) {
    runtime.grant_capability(
        "tool.read",
        abe_conformance::CapabilityScope::new("t1", "p1", "r1", None, "read"),
    );
}

/// Adapter that captures the last recorded execution outcome.
///
/// Wraps the captured outcome in an `Arc<Mutex<...>>` so the adapter can be
/// `Clone` (cheaply sharing the recorded state) and still be inspected after
/// being handed to the runtime via `set_adapter`.
#[derive(Clone, Debug, Default)]
struct RecordingAdapter {
    decision: AdapterDecision,
    healthy: bool,
    last_outcome: Arc<Mutex<Option<ExecutionOutcome>>>,
}

impl RecordingAdapter {
    fn allow() -> Self {
        Self {
            decision: AdapterDecision::Allow,
            healthy: true,
            ..Default::default()
        }
    }

    fn deny() -> Self {
        Self {
            decision: AdapterDecision::Deny {
                reason: "policy deny".to_string(),
            },
            healthy: true,
            ..Default::default()
        }
    }

    fn last(&self) -> Option<ExecutionOutcome> {
        self.last_outcome.lock().unwrap().clone()
    }
}

impl RuntimeAdapter for RecordingAdapter {
    fn protocol_version(&self) -> &str {
        "1.0.0"
    }
    fn policy_version(&self) -> &str {
        "policy-v1"
    }
    fn is_healthy(&self) -> bool {
        self.healthy
    }
    fn health(&self) -> abe_conformance::AdapterHealth {
        abe_conformance::AdapterHealth {
            healthy: self.healthy,
            last_check: "1970-01-01T00:00:00Z".to_string(),
            message: "ok".to_string(),
        }
    }
    fn intercept_tool_call(&self, _tool_call_id: &str, _action_id: &str) -> AdapterDecision {
        self.decision.clone()
    }
    fn record_execution(&self, _tool_call_id: &str, outcome: &ExecutionOutcome) {
        *self.last_outcome.lock().unwrap() = Some(outcome.clone());
    }
}

/// Fault-injectable executor with call and side-effect counters.
#[derive(Debug, Default)]
struct FaultExecutor {
    call_count: AtomicU64,
    side_effect_count: AtomicU64,
    mode: FaultMode,
}

#[derive(Clone, Debug, Default)]
enum FaultMode {
    #[default]
    Succeed,
    FailBeforeEffect,
    SucceedThenLost,
}

impl FaultExecutor {
    fn new(mode: FaultMode) -> Self {
        Self {
            call_count: AtomicU64::new(0),
            side_effect_count: AtomicU64::new(0),
            mode,
        }
    }
    fn calls(&self) -> u64 {
        self.call_count.load(Ordering::SeqCst)
    }
    fn side_effects(&self) -> u64 {
        self.side_effect_count.load(Ordering::SeqCst)
    }
}

impl abe_conformance::ToolExecutor for FaultExecutor {
    fn execute(&self, _tool_call_id: &str, _action_id: &str) -> ExecutionOutcome {
        self.call_count.fetch_add(1, Ordering::SeqCst);
        match &self.mode {
            FaultMode::Succeed => {
                self.side_effect_count.fetch_add(1, Ordering::SeqCst);
                ExecutionOutcome::Succeeded {
                    output: "ok".to_string(),
                }
            }
            FaultMode::FailBeforeEffect => ExecutionOutcome::FailedNoEffect {
                error: "boom".to_string(),
            },
            FaultMode::SucceedThenLost => {
                // Side effect occurred, then the response was lost.
                self.side_effect_count.fetch_add(1, Ordering::SeqCst);
                ExecutionOutcome::Indeterminate
            }
        }
    }
}

#[test]
fn deny_records_not_started_and_zero_executor_calls() {
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    let adapter = RecordingAdapter::deny();
    runtime.set_adapter(Box::new(adapter.clone()));
    let executor = FaultExecutor::new(FaultMode::Succeed);

    let decision = runtime.dispatch(
        &StableId::new("dispatch_denied").expect("valid"),
        Some("tc-deny"),
        &executor,
    );

    assert!(
        matches!(decision, DispatchDecision::Reject { .. }),
        "adapter deny must reject dispatch"
    );
    // Executor must never be invoked for a denied request.
    assert_eq!(executor.calls(), 0, "denied request must not call the executor");
    // The recorded outcome must be NotStarted, never Succeeded/FailedNoEffect/Indeterminate.
    assert!(
        matches!(adapter.last(), Some(ExecutionOutcome::NotStarted { .. })),
        "denial must record NotStarted, got {:?}",
        adapter.last()
    );
}

#[test]
fn capability_denial_records_not_started_and_zero_side_effects() {
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    // Deliberately do not grant the capability required by `dispatch_read_tool`.
    let executor = FaultExecutor::new(FaultMode::Succeed);

    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-cap"),
        &executor,
    );

    assert!(
        matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::MissingCapability,
                ..
            }
        ),
        "missing capability must reject dispatch"
    );
    assert_eq!(
        executor.calls(),
        0,
        "capability denial must not call the executor"
    );
    assert_eq!(
        executor.side_effects(),
        0,
        "capability denial must produce zero side effects"
    );
}

#[test]
fn failure_before_side_effect_is_failed_no_effect() {
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    grant_read_capability(&mut runtime);
    let executor = FaultExecutor::new(FaultMode::FailBeforeEffect);

    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-fail"),
        &executor,
    );

    assert!(
        matches!(decision, DispatchDecision::Reject { .. }),
        "pre-side-effect failure must reject dispatch"
    );
    assert_eq!(executor.calls(), 1, "executor must be invoked once");
    assert_eq!(
        executor.side_effects(),
        0,
        "failure before side effect must produce zero side effects"
    );
}

#[test]
fn side_effect_then_lost_response_is_indeterminate() {
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    grant_read_capability(&mut runtime);
    let executor = FaultExecutor::new(FaultMode::SucceedThenLost);

    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-lost"),
        &executor,
    );

    // Fail-closed: a lost response must not be reported as a clean success.
    assert!(
        matches!(decision, DispatchDecision::Reject { .. }),
        "indeterminate outcome must reject dispatch"
    );
    assert_eq!(executor.calls(), 1, "executor must be invoked once");
    // The side effect happened before the response was lost.
    assert_eq!(
        executor.side_effects(),
        1,
        "lost response must still count the side effect"
    );
}

#[test]
fn indeterminate_is_not_reconciled_as_success() {
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    grant_read_capability(&mut runtime);
    let executor = FaultExecutor::new(FaultMode::SucceedThenLost);

    let _decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-recon"),
        &executor,
    );

    // Reconciliation must not match an Indeterminate outcome to external state;
    // recovery must not treat it as a completed (idempotent) operation.
    let mut reconciler = abe_conformance::ExecutionReconciler::new();
    let matched = reconciler.reconcile(
        "tc-recon",
        &ExecutionOutcome::Indeterminate,
        Some("external-state".to_string()),
    );
    assert!(!matched, "Indeterminate must not reconcile as success");
    assert_eq!(
        reconciler.records().len(),
        1,
        "reconciliation record must be persisted"
    );
    assert!(!reconciler.records()[0].matched);
}

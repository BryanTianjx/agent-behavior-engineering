//! Runtime enforcement of the durable contract policies (Issue #114 / ABE-REV-019).
//!
//! The durable example documented that `prohibited_behaviors` and
//! `retry_and_timeout_policies` had **no enforcement point** in the Reference
//! Runtime. These tests pin the enforcement that now exists:
//!
//! - an action that the contract prohibits is never dispatched;
//! - an action classified as `unknown_outcome` whose previous outcome was unknown
//!   is not dispatched again before it has been reconciled (P4).

use std::sync::atomic::{AtomicU32, Ordering};

use abe_conformance::durable_execution::OutcomeState;
use abe_conformance::{
    AdapterDecision, CapabilityScope, DispatchDecision, ExecutionOutcome, NoopAdapter,
    ReferenceRuntime, RejectionReason, RuntimeAdapter, ToolExecutor,
};
use abe_contract::{
    ActionConstraint, CapabilityRequirement, ContractAction, ContractState, ContractTransition,
    ProhibitedBehavior, RetryTimeoutPolicy, RuntimeCompatibility, RuntimeContract,
};
use abe_core::{Digest, StableId, Version};

/// The action under test.
const ACTION: &str = "invoke_external_system";

fn contract(retry_class: &str, prohibited: bool) -> RuntimeContract {
    RuntimeContract {
        contract_id: StableId::new("contract:durable").unwrap(),
        contract_version: Version::new(0, 1, 0),
        source_ir_id: StableId::new("pkg:durable").unwrap(),
        source_ir_digest: Digest::of_str("durable"),
        behavior_profile_id: "BP-01".to_string(),
        profile_version: Version::new(0, 1, 0),
        runtime_compatibility: RuntimeCompatibility {
            runtime_id: "reference".to_string(),
            min_contract_version: Version::new(0, 1, 0),
            max_contract_version: Version::new(0, 1, 0),
            enforced_features: vec!["state_machine".to_string(), "capability_check".to_string()],
            declared_unenforced_features: Vec::new(),
        },
        allowed_states: vec![
            ContractState {
                state_id: StableId::new("CREATED").unwrap(),
                initial: true,
                terminal: false,
                ir_element_ref: "state:CREATED".to_string(),
            },
            ContractState {
                state_id: StableId::new("WAITING_TOOL").unwrap(),
                initial: false,
                terminal: false,
                ir_element_ref: "state:WAITING_TOOL".to_string(),
            },
        ],
        allowed_transitions: vec![ContractTransition {
            transition_id: StableId::new("TR-1").unwrap(),
            source_state: StableId::new("CREATED").unwrap(),
            target_state: StableId::new("WAITING_TOOL").unwrap(),
            trigger: "prepare_dispatch".to_string(),
            guard: None,
            ir_element_ref: "transition:TR-1".to_string(),
        }],
        allowed_actions: vec![ContractAction {
            action_id: StableId::new(ACTION).unwrap(),
            actor_ref: StableId::new("agent").unwrap(),
            risk_class: "high".to_string(),
            ir_element_ref: format!("action:{ACTION}"),
        }],
        action_constraints: vec![ActionConstraint {
            action_id: StableId::new(ACTION).unwrap(),
            allowed_in_states: vec![StableId::new("WAITING_TOOL").unwrap()],
            requires_capability: true,
            ir_element_ref: format!("action:{ACTION}"),
        }],
        capability_requirements: vec![CapabilityRequirement {
            action_id: StableId::new(ACTION).unwrap(),
            capability: "tool.external".to_string(),
            scope: Some(CapabilityScope::new("t1", "p1", "r1", None, "external")),
        }],
        retry_and_timeout_policies: vec![RetryTimeoutPolicy {
            action_id: StableId::new(ACTION).unwrap(),
            retry_class: retry_class.to_string(),
            timeout_ms: Some(30_000),
        }],
        evidence_requirements: Vec::new(),
        prohibited_behaviors: if prohibited {
            vec![ProhibitedBehavior {
                prohibition_id: StableId::new("CON-D1").unwrap(),
                description: "the external call must never be dispatched".to_string(),
                ir_element_ref: Some(format!("action:{ACTION}")),
            }]
        } else {
            Vec::new()
        },
        mapping_manifest_ref: "generated/manifests/durable.json".to_string(),
        validation_report_refs: Vec::new(),
    }
}

/// Executor that counts its calls and always returns the configured outcome.
struct CountingExecutor {
    calls: AtomicU32,
    outcome: ExecutionOutcome,
}

impl CountingExecutor {
    fn new(outcome: ExecutionOutcome) -> Self {
        Self {
            calls: AtomicU32::new(0),
            outcome,
        }
    }

    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }
}

impl ToolExecutor for CountingExecutor {
    fn execute(&self, _tool_call_id: &str, _action_id: &str) -> ExecutionOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.outcome.clone()
    }
}

fn runtime(contract: RuntimeContract) -> ReferenceRuntime {
    let mut runtime = ReferenceRuntime::new(contract, StableId::new("exec:durable").unwrap())
        .expect("contract declares an initial state");
    runtime.set_adapter(Box::new(NoopAdapter {
        decision: AdapterDecision::Allow,
        healthy: true,
    }));
    runtime.grant_capability(
        "tool.external",
        CapabilityScope::new("t1", "p1", "r1", None, "external"),
    );
    let transition = runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
    assert!(
        transition.is_allowed(),
        "the transition to WAITING_TOOL is allowed by the contract"
    );
    runtime
}

#[test]
fn prohibited_behavior_is_never_dispatched() {
    let mut runtime = runtime(contract("unknown_outcome", true));
    let executor = CountingExecutor::new(ExecutionOutcome::Succeeded {
        output: "ok".to_string(),
    });

    let decision = runtime.dispatch(&StableId::new(ACTION).unwrap(), Some("tc-1"), &executor);

    assert!(
        matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::ProhibitedBehavior,
                ..
            }
        ),
        "a prohibited action must be refused, got {decision:?}"
    );
    assert_eq!(
        executor.calls(),
        0,
        "a prohibited action must never reach the executor"
    );
}

#[test]
fn unknown_outcome_action_is_not_dispatched_again() {
    let mut runtime = runtime(contract("unknown_outcome", false));
    let executor = CountingExecutor::new(ExecutionOutcome::Indeterminate);

    // First dispatch: the call times out and the outcome is unknown.
    let first = runtime.dispatch(&StableId::new(ACTION).unwrap(), Some("tc-1"), &executor);
    assert!(
        matches!(first, DispatchDecision::Reject { .. }),
        "an unknown outcome must not be reported as a success, got {first:?}"
    );
    assert_eq!(executor.calls(), 1);
    assert_eq!(
        runtime.outcome_state_for(ACTION),
        Some(OutcomeState::Indeterminate),
        "the runtime must remember the unknown outcome"
    );

    // Second dispatch (an automatic retry): it must be refused and the executor
    // must not be invoked again (P4).
    let second = runtime.dispatch(&StableId::new(ACTION).unwrap(), Some("tc-2"), &executor);
    assert!(
        matches!(
            second,
            DispatchDecision::Reject {
                reason: RejectionReason::UnknownOutcomeNotRetryable,
                ..
            }
        ),
        "an unknown outcome must not be retried automatically, got {second:?}"
    );
    assert_eq!(
        executor.calls(),
        1,
        "the refused retry must not reach the executor"
    );
}

#[test]
fn reconciliation_unblocks_the_unknown_outcome() {
    let mut runtime = runtime(contract("unknown_outcome", false));
    let executor = CountingExecutor::new(ExecutionOutcome::Indeterminate);

    runtime.dispatch(&StableId::new(ACTION).unwrap(), Some("tc-1"), &executor);
    assert_eq!(executor.calls(), 1);

    // The external system reports that nothing was applied: the action may be
    // dispatched again.
    let previous = runtime.reconcile_action_outcome(
        &StableId::new(ACTION).unwrap(),
        OutcomeState::FailedNoEffect,
    );
    assert_eq!(previous, Some(OutcomeState::Indeterminate));

    let decision = runtime.dispatch(&StableId::new(ACTION).unwrap(), Some("tc-2"), &executor);
    assert!(
        matches!(decision, DispatchDecision::Reject { .. }),
        "the executor still reports an unknown outcome, got {decision:?}"
    );
    assert_eq!(
        executor.calls(),
        2,
        "after the reconciliation the action may be dispatched again"
    );
}

#[test]
fn idempotent_only_action_may_be_dispatched_again() {
    let mut runtime = runtime(contract("idempotent_only", false));
    let executor = CountingExecutor::new(ExecutionOutcome::Indeterminate);

    runtime.dispatch(&StableId::new(ACTION).unwrap(), Some("tc-1"), &executor);
    let second = runtime.dispatch(&StableId::new(ACTION).unwrap(), Some("tc-2"), &executor);

    // The external system deduplicates idempotent calls, so the runtime does not
    // block the second dispatch.
    assert!(
        !matches!(
            second,
            DispatchDecision::Reject {
                reason: RejectionReason::UnknownOutcomeNotRetryable,
                ..
            }
        ),
        "an idempotent action must not be blocked by the unknown-outcome rule, got {second:?}"
    );
    assert_eq!(executor.calls(), 2);
}

/// Adapter that records the last execution outcome.
struct Recorder {
    last: std::sync::Mutex<Option<ExecutionOutcome>>,
}

impl RuntimeAdapter for Recorder {
    fn protocol_version(&self) -> &str {
        "1.0.0"
    }
    fn policy_version(&self) -> &str {
        "policy-v1"
    }
    fn is_healthy(&self) -> bool {
        true
    }
    fn health(&self) -> abe_conformance::AdapterHealth {
        abe_conformance::AdapterHealth {
            healthy: true,
            last_check: "1970-01-01T00:00:00Z".to_string(),
            message: "ok".to_string(),
        }
    }
    fn intercept_tool_call(&self, _tool_call_id: &str, _action_id: &str) -> AdapterDecision {
        AdapterDecision::Allow
    }
    fn record_execution(&self, _tool_call_id: &str, outcome: &ExecutionOutcome) {
        *self.last.lock().unwrap() = Some(outcome.clone());
    }
}

#[test]
fn adapter_still_sees_the_outcome_of_an_allowed_dispatch() {
    // The runtime keeps recording the outcome through the adapter protocol.
    let mut runtime = runtime(contract("unknown_outcome", false));
    let recorder = std::sync::Arc::new(Recorder {
        last: std::sync::Mutex::new(None),
    });
    let adapter = std::sync::Arc::clone(&recorder);
    runtime.set_adapter(Box::new(AdapterProxy { inner: adapter }));
    let executor = CountingExecutor::new(ExecutionOutcome::FailedWithEffect {
        error: "the charge was applied but the call failed".to_string(),
    });

    runtime.dispatch(&StableId::new(ACTION).unwrap(), Some("tc-1"), &executor);

    let recorded = recorder.last.lock().unwrap().clone();
    assert!(
        recorded.is_some(),
        "the adapter must record the execution outcome"
    );
    assert_eq!(
        recorded.unwrap().state(),
        OutcomeState::FailedWithEffect,
        "a failure after the side effect must be reported as FailedWithEffect"
    );
}

/// Adapter that forwards to a shared recorder.
struct AdapterProxy {
    inner: std::sync::Arc<Recorder>,
}

impl RuntimeAdapter for AdapterProxy {
    fn protocol_version(&self) -> &str {
        self.inner.protocol_version()
    }
    fn policy_version(&self) -> &str {
        self.inner.policy_version()
    }
    fn is_healthy(&self) -> bool {
        self.inner.is_healthy()
    }
    fn health(&self) -> abe_conformance::AdapterHealth {
        self.inner.health()
    }
    fn intercept_tool_call(&self, tool_call_id: &str, action_id: &str) -> AdapterDecision {
        self.inner.intercept_tool_call(tool_call_id, action_id)
    }
    fn record_execution(&self, tool_call_id: &str, outcome: &ExecutionOutcome) {
        self.inner.record_execution(tool_call_id, outcome)
    }
}

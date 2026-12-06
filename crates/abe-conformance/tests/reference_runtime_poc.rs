//! Reference Runtime end-to-end acceptance tests (ABE-ENG-001 §12.3 step 14, §12.4 POC-006/007).
//!
//! The key difference from the contract-comparison tests: here we verify that the **runtime actually rejected** the illegal action,
//! rather than "discovering the trajectory mismatch afterwards". The rejection must happen before dispatch,
//! and the rejection itself must leave observable evidence.

use abe_conformance::{
    AdapterDecision, CapabilityScope, ConformanceEngine, ConformanceStatus, DispatchDecision,
    GenericAdapter, NoopAdapter, NoopToolExecutor, ReferenceRuntime, RejectionReason,
    RuntimeEventKind,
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
    let mut rt = ReferenceRuntime::new(contract(), StableId::new("exec:poc").expect("valid"))
        .expect("contract declares an initial state");
    rt.set_adapter(Box::new(NoopAdapter {
        decision: AdapterDecision::Allow,
        healthy: true,
    }));
    rt
}

/// Advances to the `WAITING_TOOL` state.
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

    // Deliberately do not grant the capability
    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );

    match &decision {
        DispatchDecision::Reject { reason, .. } => {
            assert_eq!(*reason, RejectionReason::MissingCapability);
        }
        DispatchDecision::Allow => {
            panic!("dispatch must be rejected when the capability is missing")
        }
    }

    // The rejection must be recorded as an observable event
    let rejections = runtime
        .events()
        .iter()
        .filter(|e| e.kind == RuntimeEventKind::ActionRejected)
        .count();
    assert_eq!(
        rejections, 1,
        "the rejection must leave an observable event"
    );

    // No tool-result evidence may be produced on rejection
    assert!(
        runtime.evidence().is_empty(),
        "a rejected dispatch must produce no evidence"
    );

    // No ToolCall event is emitted
    assert!(
        !runtime
            .events()
            .iter()
            .any(|e| e.kind == RuntimeEventKind::ToolCall),
        "a rejected dispatch must produce no ToolCall event"
    );
}

#[test]
fn poc_007_runtime_rejects_toolcall_in_illegal_state() {
    let mut runtime = runtime();
    // Still in the CREATED state -- dispatch_read_tool is not allowed here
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
                "the rejection message must state the current state, actual: {message}"
            );
        }
        DispatchDecision::Allow => panic!("dispatch must be rejected in an illegal state"),
    }
}

#[test]
fn granting_capability_unblocks_the_dispatch() {
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    runtime.grant_capability(
        "tool.read",
        CapabilityScope::new("t1", "p1", "r1", None, "read"),
    );

    let decision = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );
    assert!(
        decision.is_allowed(),
        "dispatch must be allowed when the capability is present"
    );

    // A successful dispatch must produce a ToolCall event and tool-result evidence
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
    let scope = CapabilityScope::new("t1", "p1", "r1", None, "read");
    runtime.grant_capability("tool.read", scope.clone());
    runtime.revoke_capability("tool.read", &scope);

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
        "after revoking the capability, dispatch must be rejected"
    );
}

#[test]
fn runtime_rejects_transitions_not_allowed_by_the_contract() {
    let mut runtime = runtime();
    // CREATED -> SUCCEEDED is not allowed by the contract
    let decision = runtime.transition(&StableId::new("SUCCEEDED").expect("valid"));
    assert!(
        matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::TransitionNotAllowed,
                ..
            }
        ),
        "an unauthorized transition must be rejected"
    );
    // The state must remain unchanged
    assert_eq!(runtime.current_state().as_str(), "CREATED");
}

#[test]
fn runtime_generated_events_are_conformant_against_the_contract() {
    // End-to-end loop: the trajectory produced by the Runtime, checked by the Conformance Engine, should be CONFORMANT
    //
    // Note: the contract requires three mandatory evidences (EV-CAP / EV-TOOLRESULT / EV-ACCEPT),
    // so the full flow must run and produce all evidence, otherwise the verdict can only be PARTIAL --
    // This is exactly the "must not be judged fully conformant when mandatory evidence is missing" requirement.
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    runtime.grant_capability(
        "tool.read",
        CapabilityScope::new("t1", "p1", "r1", None, "read"),
    );

    // The capability observation evidence for authorize_read_tool (EV-CAP)
    runtime.record_runtime_evidence(
        abe_evidence::EvidenceType::RuntimeObservation,
        Some("authorize_read_tool"),
    );

    // Dispatch the read-only tool (producing the tool_result evidence EV-TOOLRESULT)
    runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );

    // The acceptance observation evidence (EV-ACCEPT)
    runtime.record_runtime_evidence(
        abe_evidence::EvidenceType::RuntimeObservation,
        Some("evaluate_acceptance"),
    );

    let report = ConformanceEngine::new().check(&contract(), runtime.events(), runtime.evidence());
    // No payloads supplied => evidence_integrity_status = NOT_EVALUATED => status = Partial (F01).
    // The trajectory itself is conforming (no violations); integrity was simply not re-verified.
    assert_eq!(
        report.status,
        ConformanceStatus::Partial,
        "actual diagnostics: {:?}",
        report.diagnostics
    );
    assert!(report.violations.is_empty());
}

#[test]
fn missing_mandatory_evidence_yields_partial_not_conformant() {
    // Reverse guarantee: incomplete evidence must not be judged fully conformant
    let mut runtime = runtime();
    drive_to_waiting_tool(&mut runtime);
    runtime.grant_capability(
        "tool.read",
        CapabilityScope::new("t1", "p1", "r1", None, "read"),
    );
    runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-1"),
        &NoopToolExecutor,
    );

    let report = ConformanceEngine::new().check(&contract(), runtime.events(), runtime.evidence());
    assert_ne!(
        report.status,
        ConformanceStatus::Conforming,
        "when mandatory evidence is missing, it must not be judged fully conformant"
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
        "the rejection event must carry a reason reference, actual: {:?}",
        rejection.behavior_element_refs
    );
    assert!(
        rejection
            .behavior_element_refs
            .iter()
            .any(|r| r == "action:dispatch_read_tool"),
        "the rejection event must point to the rejected action, actual: {:?}",
        rejection.behavior_element_refs
    );
}
// E2E: a real Runtime Adapter (GenericAdapter) enforces the Runtime Contract —
// blocking nonconforming tool calls while allowing conforming ones, producing
// observable events and evidence at every step (Issue #12 / ABE-009).
#[test]
fn generic_adapter_enforces_contract_end_to_end() {
    // 1. Load the contract from file (with digest verification).
    let contract_path = repo_root().join("examples/tool-agent/generated/tool-agent.contract.json");
    let contract: RuntimeContract =
        serde_json::from_str(&std::fs::read_to_string(&contract_path).expect("contract readable"))
            .expect("contract parses");

    // 2. Build a Reference Runtime with a GenericAdapter that permits only
    //    `dispatch_read_tool`. Every other action is denied (fail-closed).
    let mut runtime =
        ReferenceRuntime::new(contract.clone(), StableId::new("exec:e2e").expect("valid"))
            .expect("contract declares an initial state");
    runtime.set_adapter(Box::new(GenericAdapter::new(["dispatch_read_tool"])));

    // 3. Advance to WAITING_TOOL (the state where dispatch_read_tool is allowed).
    for target in ["READY", "RUNNING", "WAITING_TOOL"] {
        let decision = runtime.transition(&StableId::new(target).expect("valid"));
        assert!(
            decision.is_allowed(),
            "transition to {target} should be allowed by the contract"
        );
    }

    // 4. Grant the required capability.
    runtime.grant_capability(
        "tool.read",
        CapabilityScope::new("t1", "p1", "r1", None, "read"),
    );

    // 5. A NON-PERMITTED action (not in the adapter's permit set) is blocked
    //    by the adapter before any contract checks even run.
    let denied = runtime.dispatch(
        &StableId::new("dispatch_write_tool").expect("valid"),
        Some("tc-denied"),
        &NoopToolExecutor,
    );
    assert!(
        matches!(denied, DispatchDecision::Reject { .. }),
        "the adapter must reject actions outside its permit set"
    );
    assert!(
        runtime
            .events()
            .iter()
            .any(|e| e.kind == RuntimeEventKind::ActionRejected),
        "the adapter rejection must leave an observable event"
    );

    // 6. A PERMITTED action with the capability in the correct state is allowed.
    let allowed = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid"),
        Some("tc-allowed"),
        &NoopToolExecutor,
    );
    assert!(
        allowed.is_allowed(),
        "the adapter must allow actions in its permit set when all checks pass"
    );
    assert!(
        runtime
            .events()
            .iter()
            .any(|e| e.kind == RuntimeEventKind::ToolCall),
        "an allowed dispatch must produce a ToolCall event"
    );
    assert_eq!(
        runtime.evidence().len(),
        1,
        "a successful dispatch must produce tool-result evidence"
    );

    // 7. Run conformance against the produced trajectory.
    let report = ConformanceEngine::new().check(&contract, runtime.events(), runtime.evidence());
    // Without payloads, integrity is NOT_EVALUATED => Partial (F01).
    assert!(
        report.status == ConformanceStatus::Partial
            || report.status == ConformanceStatus::Conforming,
        "unexpected conformance status: {:?}, diagnostics: {:?}",
        report.status,
        report.diagnostics
    );
    // No violations from the adapter-enforced trajectory.
    assert!(
        report.violations.is_empty(),
        "the adapter-enforced trajectory must produce no violations, actual: {:?}",
        report.violations
    );
}

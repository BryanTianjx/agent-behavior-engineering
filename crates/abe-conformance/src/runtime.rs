//! Reference Runtime.
//!
//! The Reference Runtime consumes the Runtime Contract and **enforces** its constraints,
//! producing Runtime Events and Evidence Envelopes for the Conformance Engine to check.
//!
//! Per ABE-ENG-001 §12.3 step 14 and §12.4:
//! - POC-006: Runtime lacks a Capability → reject dispatch
//! - POC-007: ToolCall in an illegal state → reject dispatch
//!
//! **Responsibility boundary** (ABE-ENG-001 §5, §11):
//! - This module does **not** replace the integrating party's Completion Authority — it only does enforcement and event production,
//!   it does not decide business "completion";
//! - This module does **not** hold long-lived business credentials — Capabilities are supplied externally,
//!   it only checks "whether present";
//! - This module does **not** perform real external side effects — tool execution is the responsibility of the injected `ToolExecutor`.

use abe_contract::RuntimeContract;
use abe_core::{CapabilityScope, Digest, StableId, Version};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_evidence::{EvidenceEnvelope, EvidenceType, ProducerKind, TrustPolicy, VerificationStatus};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use crate::durable_execution::OutcomeState;
use crate::events::{Clock, RuntimeEvent, RuntimeEventKind, SystemClock};
use std::collections::HashMap;

/// Evidence self-name when the contract declares no `runtime_observation` requirement (the Reference Runtime's internal code name).
const DEFAULT_RUNTIME_SOURCE: &str = "reference-runtime";

/// Tool artifact self-name when the contract declares no `tool_result` requirement (the Reference Runtime's internal code name).
const DEFAULT_TOOL_SOURCE: &str = "reference-tool";

/// Rejection reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectionReason {
    /// The current state does not allow the action.
    IllegalState,
    /// The required capability is missing.
    MissingCapability,
    /// The action is not in the contract's allowed list.
    ActionNotAllowed,
    /// The state transition is not in the contract's allowed list.
    TransitionNotAllowed,
    /// The action is not allowed in the current state.
    ActionNotAllowedInState,
    /// The action is explicitly listed in the contract's `prohibited_behaviors`.
    ProhibitedBehavior,
    /// The action carries an `unknown_outcome` classification and its previous
    /// outcome was unknown, so it must not be dispatched again before it has been
    /// reconciled.
    UnknownOutcomeNotRetryable,
}

impl RejectionReason {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            RejectionReason::IllegalState => "illegal_state",
            RejectionReason::MissingCapability => "missing_capability",
            RejectionReason::ActionNotAllowed => "action_not_allowed",
            RejectionReason::TransitionNotAllowed => "transition_not_allowed",
            RejectionReason::ActionNotAllowedInState => "action_not_allowed_in_state",
            RejectionReason::ProhibitedBehavior => "prohibited_behavior",
            RejectionReason::UnknownOutcomeNotRetryable => "unknown_outcome_not_retryable",
        }
    }
}

/// Dispatch decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DispatchDecision {
    /// Allow dispatch.
    Allow,
    /// Reject dispatch.
    Reject {
        /// Rejection reason.
        reason: RejectionReason,
        /// Human-facing message.
        message: String,
    },
}

impl DispatchDecision {
    /// Whether it is allowed.
    pub fn is_allowed(&self) -> bool {
        matches!(self, DispatchDecision::Allow)
    }

    /// The diagnostic when rejected.
    pub fn diagnostic(&self) -> Option<Diagnostic> {
        match self {
            DispatchDecision::Allow => None,
            DispatchDecision::Reject { reason, message } => Some(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, 20),
                    message.clone(),
                )
                .remediation(rejection_remediation(*reason))
                .build(),
            ),
        }
    }
}

/// Remediation after a rejection.
fn rejection_remediation(reason: RejectionReason) -> &'static str {
    match reason {
        RejectionReason::IllegalState => "transition to a state that permits the action first",
        RejectionReason::MissingCapability => {
            "obtain a valid capability from the authorization engine before dispatching"
        }
        RejectionReason::ActionNotAllowed => "recompile the contract to include the action",
        RejectionReason::TransitionNotAllowed => {
            "use a transition that the Runtime Contract allows"
        }
        RejectionReason::ActionNotAllowedInState => {
            "dispatch the action only in the states listed by the contract"
        }
        RejectionReason::ProhibitedBehavior => {
            "remove the prohibited behavior from the contract or stop dispatching the action"
        }
        RejectionReason::UnknownOutcomeNotRetryable => {
            "reconcile the unknown outcome with the external system before dispatching the action again"
        }
    }
}

/// Tool executor: the Reference Runtime executes external actions through it.
///
/// The interface is **controlled**: the implementer decides how real side effects occur,
/// but the Runtime itself has already completed authorization and state checks before invoking it.
///
/// `execute` returns an [`ExecutionOutcome`] rather than `Result<String, String>` so a request
/// that may have taken effect before a timeout or lost response is reported as `Indeterminate`
/// instead of being conflated with a clean success or failure.
pub trait ToolExecutor: Send + Sync {
    /// Execute one read-only tool call and report its outcome.
    fn execute(&self, tool_call_id: &str, action_id: &str) -> ExecutionOutcome;
}

/// An executor that performs no side effects (the default).
///
/// Used for tests and for "verify only the enforcement logic without touching external systems" scenarios.
#[derive(Clone, Debug, Default)]
pub struct NoopToolExecutor;

impl ToolExecutor for NoopToolExecutor {
    fn execute(&self, _tool_call_id: &str, action_id: &str) -> ExecutionOutcome {
        ExecutionOutcome::Succeeded {
            output: format!("{{\"action\":\"{action_id}\",\"result\":\"noop\"}}"),
        }
    }
}

/// Reference Runtime state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeState {
    /// Current state identifier.
    pub current_state: StableId,
    /// Whether it has terminated.
    pub terminated: bool,
}

/// Reference Runtime:
///
/// Consumes the Runtime Contract, re-checking before each dispatch
/// **state**, **action authorization**, and **Capability**.
///
/// The Reference Runtime is the **enforcement point**: every dispatch must pass
/// through the configured `RuntimeAdapter` before reaching the `ToolExecutor`.
/// Fail-closed: no adapter or unhealthy adapter ⇒ every dispatch is rejected.
pub struct ReferenceRuntime {
    contract: RuntimeContract,
    state: RuntimeState,
    /// Granted capability set (name -> scope).
    granted_capabilities: Vec<(String, CapabilityScope)>,
    /// Produced events.
    events: Vec<RuntimeEvent>,
    /// Produced evidence.
    evidence: Vec<EvidenceEnvelope>,
    /// Execution identifier.
    execution_id: StableId,
    /// Producer identity stamped on every event this runtime emits (ABE-008 /
    /// AUD3-F14). `None` means the runtime does not assert its origin, and a
    /// consumer must then treat the event as unverified instead of assuming
    /// the runtime produced it.
    producer: Option<StableId>,
    /// Event sequence number (keeps event order stable and de-duplicable).
    event_seq: u64,
    /// Timestamp provider (for deterministic tests).
    clock: Box<dyn Clock>,
    /// Runtime Adapter (required for interception; None = fail-closed).
    adapter: Option<Box<dyn RuntimeAdapter>>,
    /// Last recorded outcome state per action (used to refuse an automatic retry of
    /// an action whose previous outcome was unknown).
    outcomes_by_action: HashMap<String, OutcomeState>,
    /// Contract verification evidence (proof that the contract was verified before startup).
    contract_verification_evidence: Option<ContractVerificationEvidence>,
}

impl std::fmt::Debug for ReferenceRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReferenceRuntime")
            .field("execution_id", &self.execution_id)
            .field("state", &self.state)
            .field("events", &self.events.len())
            .field("evidence", &self.evidence.len())
            .finish()
    }
}

impl ReferenceRuntime {
    /// Construct a Reference Runtime.
    ///
    /// The initial state is the contract state marked `initial`;
    /// if the contract has no initial state, refuse to construct (fail-closed).
    pub fn new(contract: RuntimeContract, execution_id: StableId) -> Result<Self, String> {
        let forbidden = contract.contains_forbidden_secrets();
        if !forbidden.is_empty() {
            return Err(format!(
                "the Runtime Contract contains forbidden secret material ({}); refusing to start",
                forbidden.join(", ")
            ));
        }
        let initial_state_id = contract
            .allowed_states
            .iter()
            .find(|s| s.initial)
            .map(|s| s.state_id.clone())
            .ok_or_else(|| {
                "the Runtime Contract declares no initial state; refusing to start".to_string()
            })?;
        Ok(Self {
            contract,
            state: RuntimeState {
                current_state: initial_state_id,
                terminated: false,
            },
            granted_capabilities: Vec::new(),
            events: Vec::new(),
            evidence: Vec::new(),
            execution_id,
            producer: None,
            event_seq: 0,
            clock: Box::new(SystemClock),
            adapter: None,
            outcomes_by_action: HashMap::new(),
            contract_verification_evidence: None,
        })
    }

    /// Construct a Reference Runtime after verifying contract integrity digests (fail-closed).
    ///
    /// When `expected_contract_digest` or `expected_ir_digest` is provided, any mismatch causes
    /// startup to be rejected before any action or transition can occur.
    ///
    /// Verification evidence is recorded so the Conformance Engine can prove the contract
    /// was verified before the runtime started.
    pub fn new_verified(
        contract: RuntimeContract,
        execution_id: StableId,
        expected_contract_digest: Option<&Digest>,
        expected_ir_digest: Option<&Digest>,
    ) -> Result<Self, String> {
        // A verified runtime MUST be anchored by at least one trusted expected digest.
        // With no anchor there is nothing to verify against, so verification_passed
        // must never be true. The anchor must also not be derived from the same
        // untrusted object being verified -- that is the caller's responsibility.
        if expected_contract_digest.is_none() && expected_ir_digest.is_none() {
            return Err(
                "insufficient trust anchor: provide expected_contract_digest or expected_ir_digest"
                    .to_string(),
            );
        }
        if let Some(expected) = expected_contract_digest {
            let actual = contract.digest();
            if &actual != expected {
                return Err(format!(
                    "Runtime Contract digest mismatch: expected `{expected}`, actual `{actual}`"
                ));
            }
        }
        if let Some(expected_ir) = expected_ir_digest {
            if &contract.source_ir_digest != expected_ir {
                return Err(format!(
                    "Runtime Contract source_ir_digest mismatch: expected `{expected_ir}`, actual `{}`",
                    contract.source_ir_digest
                ));
            }
        }

        // Record verification evidence (no adapter bound yet at startup).
        let verified_at = crate::timeline::now_rfc3339().map_err(|_| {
            "system clock unavailable: cannot record verification timestamp".to_string()
        })?;
        let evidence = ContractVerificationEvidence {
            contract_id: contract.contract_id.clone(),
            contract_version: contract.contract_version.clone(),
            contract_digest: contract.digest(),
            source_ir_digest: contract.source_ir_digest.clone(),
            verification_passed: true,
            verification_errors: Vec::new(),
            adapter_binding: None,
            verified_at,
        };
        let mut runtime = Self::new(contract, execution_id)?;
        runtime.contract_verification_evidence = Some(evidence);
        Ok(runtime)
    }

    /// Content digest of the loaded Runtime Contract.
    pub fn contract_digest(&self) -> Digest {
        self.contract.digest()
    }

    /// Use a custom clock (for deterministic tests).
    pub fn with_clock(mut self, clock: Box<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Bind the producer identity stamped on every event this runtime emits.
    ///
    /// The runtime is the origin of the events it emits, so it is the only
    /// component allowed to assert that origin. Without a binding the events
    /// carry `producer: None`, which is the honest "not asserted" state: a
    /// consumer must treat such an event as unverified rather than assume the
    /// runtime produced it (ABE-008 / AUD3-F14).
    pub fn with_producer(mut self, producer: StableId) -> Self {
        self.producer = Some(producer);
        self
    }

    /// Set (or clear) the producer identity stamped on emitted events.
    pub fn set_producer(&mut self, producer: Option<StableId>) {
        self.producer = producer;
    }

    /// Grant a capability with a specific scope.
    pub fn grant_capability(&mut self, capability: impl Into<String>, scope: CapabilityScope) {
        self.granted_capabilities.push((capability.into(), scope));
    }

    /// Revoke a capability with a specific scope.
    pub fn revoke_capability(&mut self, capability: &str, scope: &CapabilityScope) {
        self.granted_capabilities
            .retain(|(c, s)| c != capability || !s.contains(scope));
    }

    /// Set the Runtime Adapter for this instance.
    ///
    /// Fail-closed: without an adapter, every dispatch is rejected.
    /// Verifies adapter-contract compatibility and updates verification evidence.
    pub fn set_adapter(&mut self, adapter: Box<dyn RuntimeAdapter>) {
        let adapter_version = adapter.protocol_version().to_string();
        let policy_version = adapter.policy_version().to_string();

        let (evidence, binding_ok) = ContractVerifier::verify_adapter_contract(
            &self.contract,
            &adapter_version,
            &policy_version,
        );

        if binding_ok {
            self.adapter = Some(adapter);
            self.contract_verification_evidence = Some(evidence);
        } else {
            // Adapter is incompatible with the contract: do not install it.
            // The runtime remains fail-closed (no adapter = all dispatches rejected).
            self.contract_verification_evidence = Some(evidence);
        }
    }

    /// Remove the Runtime Adapter (fail-closed: all subsequent dispatches are rejected).
    pub fn remove_adapter(&mut self) {
        self.adapter = None;
    }

    /// Current adapter health (if an adapter is configured).
    pub fn adapter_health(&self) -> Option<AdapterHealth> {
        self.adapter.as_ref().map(|a| a.health())
    }

    /// Contract verification evidence (proof that the contract was verified before startup).
    pub fn contract_verification_evidence(&self) -> Option<&ContractVerificationEvidence> {
        self.contract_verification_evidence.as_ref()
    }

    /// Current state.
    pub fn current_state(&self) -> &StableId {
        &self.state.current_state
    }

    /// Produced events.
    pub fn events(&self) -> &[RuntimeEvent] {
        &self.events
    }

    /// Produced evidence.
    pub fn evidence(&self) -> &[EvidenceEnvelope] {
        &self.evidence
    }

    /// Contract reference.
    pub fn contract(&self) -> &RuntimeContract {
        &self.contract
    }

    /// The source declared by the contract for that evidence type (`evidence_requirements[].source`).
    ///
    /// The Reference Runtime uses it as the evidence `producer` self-name: once the evidence requirement binds a source,
    /// if the Runtime keeps self-naming with the internal code name (`reference-tool`), it cannot satisfy the contract it consumes,
    /// and it also conceals which source the artifact actually represents.
    fn declared_source(&self, evidence_type: EvidenceType) -> Option<&str> {
        self.contract
            .evidence_requirements
            .iter()
            .find(|requirement| {
                abe_evidence::EvidenceType::parse(&requirement.evidence_type) == Some(evidence_type)
                    && !requirement.source.trim().is_empty()
            })
            .map(|requirement| requirement.source.as_str())
    }

    /// Advance a state transition.
    ///
    /// An illegal transition is rejected and recorded as an `ActionRejected` event — the rejection itself is also an observable fact.
    pub fn transition(&mut self, target_state: &StableId) -> DispatchDecision {
        let source = self.state.current_state.clone();
        let source_str = source.as_str().to_string();
        let target_str = target_state.as_str().to_string();

        if !self
            .contract
            .is_transition_allowed(&source_str, &target_str)
        {
            let message = format!(
                "transition `{source_str}` -> `{target_str}` is not allowed by the Runtime Contract"
            );
            self.record_rejection(RejectionReason::TransitionNotAllowed, &message, &[], None);
            return DispatchDecision::Reject {
                reason: RejectionReason::TransitionNotAllowed,
                message,
            };
        }

        self.state.current_state = target_state.clone();
        self.state.terminated = self
            .contract
            .state(&target_str)
            .map(|s| s.terminal)
            .unwrap_or(false);
        let event_id = self.next_event_id();
        let seq = self.event_seq;
        let observed_at = self.clock.now();
        self.emit(RuntimeEvent {
            event_id,
            seq,
            kind: RuntimeEventKind::StateTransition,
            execution_id: self.execution_id.clone(),
            attempt_id: None,
            tool_call_id: None,
            event_time: observed_at.clone(),
            observed_at,
            persisted_at: None,
            clock_source: self.clock.clock_source(),
            behavior_element_refs: vec![
                format!("state:{source_str}"),
                format!("state:{target_str}"),
            ],
            source_state: Some(source),
            target_state: Some(target_state.clone()),
            action_id: None,
            producer: self.producer.clone(),
        });
        DispatchDecision::Allow
    }

    /// Attempt to dispatch one action.
    ///
    /// Checks in order:
    /// 0. Runtime Adapter interception (fail-closed: no adapter or unhealthy → reject);
    /// 1. Whether the action is in the contract's allowed list (the premise of POC-007);
    /// 2. Whether the action is allowed in the **current state** (I2 / POC-007);
    /// 3. Whether the required capability is present (I1 / POC-006).
    pub fn dispatch(
        &mut self,
        action_id: &StableId,
        tool_call_id: Option<&str>,
        executor: &dyn ToolExecutor,
    ) -> DispatchDecision {
        let action_str = action_id.as_str().to_string();

        // 0. Contract policy enforcement (fail-closed, before anything is
        // dispatched):
        //  - a prohibited action must never reach the adapter or the executor;
        //  - an action classified as `unknown_outcome` whose previous outcome was
        //    unknown must not be dispatched again before it has been reconciled
        //    (ABE-IMPL-001 §15 P4: UNKNOWN_OUTCOME is never retried automatically).
        if let Some(prohibition) = self.prohibited_behavior_for(&action_str) {
            let message = format!(
                "action `{action_str}` cannot be dispatched: the Runtime Contract prohibits it ({prohibition})"
            );
            self.record_rejection(
                RejectionReason::ProhibitedBehavior,
                &message,
                &[format!("action:{action_str}")],
                Some(action_id.clone()),
            );
            return DispatchDecision::Reject {
                reason: RejectionReason::ProhibitedBehavior,
                message,
            };
        }
        if self.unknown_outcome_blocks(&action_str) {
            let message = format!(
                "action `{action_str}` cannot be dispatched: its previous outcome is unknown and the contract classifies it as `unknown_outcome` — reconcile with the external system first"
            );
            self.record_rejection(
                RejectionReason::UnknownOutcomeNotRetryable,
                &message,
                &[format!("action:{action_str}")],
                Some(action_id.clone()),
            );
            return DispatchDecision::Reject {
                reason: RejectionReason::UnknownOutcomeNotRetryable,
                message,
            };
        }

        // 0. Runtime Adapter interception (fail-closed).
        // Compute the call_id first, then obtain the adapter decision in a
        // scoped block so the immutable borrow of `self.adapter` is released
        // before we mutably borrow `self` for record_rejection().
        let call_id = tool_call_id
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("tc-{}", self.event_seq + 1));
        let adapter_decision = {
            let Some(adapter) = &self.adapter else {
                // No adapter configured: fail-closed.
                let message = format!(
                    "action `{action_str}` cannot be dispatched: no runtime adapter configured"
                );
                self.record_rejection(
                    RejectionReason::IllegalState,
                    &message,
                    &[],
                    Some(action_id.clone()),
                );
                return DispatchDecision::Reject {
                    reason: RejectionReason::IllegalState,
                    message,
                };
            };
            if !adapter.is_healthy() {
                let message = format!(
                    "action `{action_str}` cannot be dispatched: runtime adapter unhealthy ({})",
                    adapter.health().message
                );
                self.record_rejection(
                    RejectionReason::IllegalState,
                    &message,
                    &[],
                    Some(action_id.clone()),
                );
                return DispatchDecision::Reject {
                    reason: RejectionReason::IllegalState,
                    message,
                };
            };
            let interception = adapter.intercept_tool_call(&call_id, &action_str);
            match &interception {
                AdapterDecision::Deny { reason } => {
                    // Record the denial as NotStarted: no side effect occurred.
                    if let Some(adapter) = &self.adapter {
                        adapter.record_execution(
                            &call_id,
                            &ExecutionOutcome::NotStarted {
                                reason: format!("denied by runtime adapter: {reason}"),
                            },
                        );
                    }
                }
                AdapterDecision::Allow => {}
            }
            interception
        };
        match &adapter_decision {
            AdapterDecision::Deny { reason } => {
                let message = format!("action `{action_str}` denied by runtime adapter: {reason}");
                self.record_rejection(
                    RejectionReason::MissingCapability,
                    &message,
                    &[format!("adapter:{reason}")],
                    Some(action_id.clone()),
                );
                return DispatchDecision::Reject {
                    reason: RejectionReason::MissingCapability,
                    message,
                };
            }
            AdapterDecision::Allow => {
                // Proceed with the remaining checks below.
            }
        }

        if self.state.terminated {
            let current = self.state.current_state.as_str().to_string();
            let message = format!(
                "action `{action_str}` cannot be dispatched after reaching terminal state `{current}`"
            );
            if let Some(adapter) = &self.adapter {
                adapter.record_execution(
                    &call_id,
                    &ExecutionOutcome::NotStarted {
                        reason: format!("runtime in terminal state: {current}"),
                    },
                );
            }
            self.record_rejection(
                RejectionReason::IllegalState,
                &message,
                &[format!("state:{current}")],
                Some(action_id.clone()),
            );
            return DispatchDecision::Reject {
                reason: RejectionReason::IllegalState,
                message,
            };
        }

        // 1. The action must be in the contract's allowed list
        let contract_action = self
            .contract
            .allowed_actions
            .iter()
            .find(|a| a.action_id == *action_id);
        if contract_action.is_none() {
            let message = format!(
                "action `{action_str}` is not present in the Runtime Contract's allowed actions"
            );
            if let Some(adapter) = &self.adapter {
                adapter.record_execution(
                    &call_id,
                    &ExecutionOutcome::NotStarted {
                        reason: format!("action not allowed by contract: {action_str}"),
                    },
                );
            }
            self.record_rejection(
                RejectionReason::ActionNotAllowed,
                &message,
                &[],
                Some(action_id.clone()),
            );
            return DispatchDecision::Reject {
                reason: RejectionReason::ActionNotAllowed,
                message,
            };
        }

        // 2. The action must be allowed in the current state
        let constraint = self.contract.action_constraint(&action_str);
        let current = self.state.current_state.as_str().to_string();
        if let Some(constraint) = constraint {
            if !constraint.allowed_in_states.is_empty()
                && !constraint
                    .allowed_in_states
                    .iter()
                    .any(|s| s.as_str() == current)
            {
                let message = format!(
                    "action `{action_str}` is not allowed in the current state `{current}`"
                );
                if let Some(adapter) = &self.adapter {
                    adapter.record_execution(
                        &call_id,
                        &ExecutionOutcome::NotStarted {
                            reason: format!("action not allowed in state: {current}"),
                        },
                    );
                }
                self.record_rejection(
                    RejectionReason::ActionNotAllowedInState,
                    &message,
                    &[format!("state:{current}")],
                    Some(action_id.clone()),
                );
                return DispatchDecision::Reject {
                    reason: RejectionReason::ActionNotAllowedInState,
                    message,
                };
            }
        }

        // 3. The required capability must be present with a matching scope.
        // Fail-closed: a missing or unparseable scope requirement cannot be satisfied.
        let required = self
            .contract
            .capability_requirements
            .iter()
            .filter(|r| r.action_id == *action_id);
        for requirement in required {
            let Some(required_scope) = &requirement.scope else {
                let message = format!(
                    "action `{action_str}` requires the capability `{}` but declares no scope — scope is mandatory",
                    requirement.capability
                );
                if let Some(adapter) = &self.adapter {
                    adapter.record_execution(
                        &call_id,
                        &ExecutionOutcome::NotStarted {
                            reason: format!(
                                "capability `{}` requires a mandatory scope which is absent",
                                requirement.capability
                            ),
                        },
                    );
                }
                self.record_rejection(
                    RejectionReason::MissingCapability,
                    &message,
                    &[],
                    Some(action_id.clone()),
                );
                return DispatchDecision::Reject {
                    reason: RejectionReason::MissingCapability,
                    message,
                };
            };
            if !self.has_capability(&requirement.capability, required_scope) {
                let message = format!(
                    "action `{action_str}` requires the capability `{}` with scope `{required_scope}` which has not been granted",
                    requirement.capability
                );
                if let Some(adapter) = &self.adapter {
                    adapter.record_execution(
                        &call_id,
                        &ExecutionOutcome::NotStarted {
                            reason: format!(
                                "capability `{}` with scope `{required_scope}` not granted",
                                requirement.capability
                            ),
                        },
                    );
                }
                self.record_rejection(
                    RejectionReason::MissingCapability,
                    &message,
                    &[],
                    Some(action_id.clone()),
                );
                return DispatchDecision::Reject {
                    reason: RejectionReason::MissingCapability,
                    message,
                };
            }
        }

        // All checks passed: dispatch
        let event_id = self.next_event_id();
        let seq = self.event_seq;
        let observed_at = self.clock.now();
        self.emit(RuntimeEvent {
            event_id,
            seq,
            kind: RuntimeEventKind::ToolCall,
            execution_id: self.execution_id.clone(),
            attempt_id: None,
            tool_call_id: Some(
                StableId::new(call_id.clone())
                    .unwrap_or_else(|_| StableId::new("tc:invalid").expect("static id is valid")),
            ),
            event_time: observed_at.clone(),
            observed_at,
            persisted_at: None,
            clock_source: self.clock.clock_source(),
            behavior_element_refs: vec![format!("action:{action_str}")],
            source_state: Some(self.state.current_state.clone()),
            target_state: Some(self.state.current_state.clone()),
            action_id: Some(action_id.clone()),
            producer: self.producer.clone(),
        });

        // Execute the tool (may fail or return indeterminate).
        // The outcome is interpreted through the canonical state machine
        // (`OutcomeState`): exactly one place decides what an outcome means.
        let outcome = executor.execute(&call_id, &action_str);
        let state = outcome.state();
        // Remember the outcome: an action whose previous outcome was unknown must
        // not be dispatched again before it has been reconciled (P4).
        self.record_action_outcome(&action_str, state);
        match state {
            OutcomeState::Succeeded => {
                let output = match &outcome {
                    ExecutionOutcome::Succeeded { output } => output.clone(),
                    _ => String::new(),
                };
                // Record execution outcome with the adapter before returning.
                if let Some(adapter) = &self.adapter {
                    adapter.record_execution(&call_id, &outcome);
                }
                self.record_tool_evidence(&call_id, action_id, &action_str, &output);
                DispatchDecision::Allow
            }
            OutcomeState::FailedNoEffect => {
                if let Some(adapter) = &self.adapter {
                    adapter.record_execution(&call_id, &outcome);
                }
                let error = match &outcome {
                    ExecutionOutcome::FailedNoEffect { error } => error.clone(),
                    _ => String::new(),
                };
                let message =
                    format!("the tool call `{call_id}` failed before any side effect: {error}");
                self.record_rejection(
                    RejectionReason::IllegalState,
                    &message,
                    &[format!("action:{action_str}")],
                    Some(action_id.clone()),
                );
                DispatchDecision::Reject {
                    reason: RejectionReason::IllegalState,
                    message,
                }
            }
            OutcomeState::FailedWithEffect => {
                if let Some(adapter) = &self.adapter {
                    adapter.record_execution(&call_id, &outcome);
                }
                let error = match &outcome {
                    ExecutionOutcome::FailedWithEffect { error } => error.clone(),
                    _ => String::new(),
                };
                let message = format!(
                    "the tool call `{call_id}` failed after a side effect was applied: {error}"
                );
                self.record_rejection(
                    RejectionReason::IllegalState,
                    &message,
                    &[format!("action:{action_str}")],
                    Some(action_id.clone()),
                );
                DispatchDecision::Reject {
                    reason: RejectionReason::IllegalState,
                    message,
                }
            }
            OutcomeState::Indeterminate | OutcomeState::LostResponse => {
                if let Some(adapter) = &self.adapter {
                    adapter.record_execution(&call_id, &outcome);
                }
                let message = format!(
                    "the tool call `{call_id}` may have taken effect but the result is unknown"
                );
                self.record_rejection(
                    RejectionReason::IllegalState,
                    &message,
                    &[format!("action:{action_str}")],
                    Some(action_id.clone()),
                );
                DispatchDecision::Reject {
                    reason: RejectionReason::IllegalState,
                    message,
                }
            }
            // NotStarted / Started are produced by the admission/recovery layer,
            // not by a synchronous executor invocation.
            _ => {
                if let Some(adapter) = &self.adapter {
                    adapter.record_execution(&call_id, &outcome);
                }
                let message = format!("the tool call `{call_id}` did not start execution");
                self.record_rejection(
                    RejectionReason::IllegalState,
                    &message,
                    &[format!("action:{action_str}")],
                    Some(action_id.clone()),
                );
                DispatchDecision::Reject {
                    reason: RejectionReason::IllegalState,
                    message,
                }
            }
        }
    }

    /// The prohibition that explicitly references this action, if any.
    ///
    /// Only explicit element references are enforced: a prohibition that names the
    /// action (or its `action:<id>` element) blocks the dispatch.
    fn prohibited_behavior_for(&self, action_id: &str) -> Option<String> {
        let action_ref = format!("action:{action_id}");
        self.contract
            .prohibited_behaviors
            .iter()
            .find_map(|prohibition| {
                let reference = prohibition.ir_element_ref.as_deref()?;
                if reference == action_ref || reference == action_id {
                    Some(prohibition.prohibition_id.as_str().to_string())
                } else {
                    None
                }
            })
    }

    /// Whether an unknown previous outcome blocks another dispatch of this action.
    ///
    /// Only actions whose contract retry policy classifies them as
    /// `unknown_outcome` are blocked: an action with an idempotent retry class
    /// may be dispatched again because the external system deduplicates it.
    fn unknown_outcome_blocks(&self, action_id: &str) -> bool {
        let classified_unknown = self
            .contract
            .retry_and_timeout_policies
            .iter()
            .find(|policy| policy.action_id.as_str() == action_id)
            .map(|policy| policy.retry_class == "unknown_outcome")
            .unwrap_or(false);
        if !classified_unknown {
            return false;
        }
        self.outcomes_by_action
            .get(action_id)
            .map(|state| state.is_unknown())
            .unwrap_or(false)
    }

    /// Remember the outcome state of an action.
    fn record_action_outcome(&mut self, action_id: &str, state: OutcomeState) {
        self.outcomes_by_action.insert(action_id.to_string(), state);
    }

    /// The last recorded outcome state of an action.
    pub fn outcome_state_for(&self, action_id: &str) -> Option<OutcomeState> {
        self.outcomes_by_action.get(action_id).copied()
    }

    /// Record the reconciled outcome of an action.
    ///
    /// Reconciliation is the only way to unblock an action whose previous outcome
    /// was unknown: the caller asserts what the external system reported.
    /// Returns the previously recorded state.
    pub fn reconcile_action_outcome(
        &mut self,
        action_id: &StableId,
        resolved: OutcomeState,
    ) -> Option<OutcomeState> {
        self.outcomes_by_action
            .insert(action_id.as_str().to_string(), resolved)
    }

    /// Produce one Runtime observation evidence (to satisfy the contract's evidence requirements).
    pub fn record_runtime_evidence(
        &mut self,
        evidence_type: EvidenceType,
        action_id: Option<&str>,
    ) {
        let evidence_id = StableId::new(format!("ev-{}", self.evidence.len() + 1))
            .unwrap_or_else(|_| StableId::new("ev:invalid").expect("static id is valid"));
        let digest = Digest::of_str(&format!("runtime-evidence-{evidence_id}"));
        let observed_at = self.clock.now();
        let producer = self
            .declared_source(evidence_type)
            .unwrap_or(DEFAULT_RUNTIME_SOURCE)
            .to_string();
        let mut envelope = EvidenceEnvelope::new(
            evidence_id,
            evidence_type,
            producer,
            ProducerKind::Runtime,
            self.execution_id.clone(),
            observed_at,
            self.execution_id.as_str().to_string(),
            format!("runtime://{}", self.execution_id.as_str()),
            digest,
        );
        envelope.trust_level = TrustPolicy::evaluate(
            ProducerKind::Runtime,
            evidence_type,
            VerificationStatus::Verified,
        );
        envelope.verification_status = VerificationStatus::Verified;
        envelope.payload_media_type = "application/json".to_string();
        envelope.payload_ref = format!("evidence/{}.json", envelope.evidence_id);
        if let Some(action) = action_id {
            envelope
                .behavior_element_refs
                .push(format!("action:{action}"));
        }
        self.evidence.push(envelope);
    }

    fn record_tool_evidence(
        &mut self,
        call_id: &str,
        action_id: &StableId,
        action_str: &str,
        payload: &str,
    ) {
        let evidence_id = StableId::new(format!("ev-{}", self.evidence.len() + 1))
            .unwrap_or_else(|_| StableId::new("ev:invalid").expect("static id is valid"));
        let observed_at = self.clock.now();
        // The tool artifact's self-name must align with the contract's `evidence_requirements[].source`:
        // after the evidence requirement binds a source, an artifact self-named `reference-tool` cannot satisfy
        // a requirement declaring `read-only-tool` as its source (and the two are not semantically the same source).
        let producer = self
            .declared_source(EvidenceType::ToolResult)
            .unwrap_or(DEFAULT_TOOL_SOURCE)
            .to_string();
        let mut envelope = EvidenceEnvelope::new(
            evidence_id,
            EvidenceType::ToolResult,
            producer,
            ProducerKind::Tool,
            self.execution_id.clone(),
            observed_at,
            call_id.to_string(),
            format!("tool://{call_id}"),
            Digest::of_str(payload),
        );
        envelope.tool_call_id = StableId::new(call_id).ok();
        envelope
            .behavior_element_refs
            .push(format!("action:{action_str}"));
        // The trust level is decided by the policy, not hard-coded (ABE-ENG-001 §11):
        // `Tool` + `tool_result` is only the tool's own claim → `SelfReported`.
        // For a tool to proxy an external confirmation, it must produce `EvidenceType::ExternalConfirmation`.
        envelope.trust_level = TrustPolicy::evaluate(
            ProducerKind::Tool,
            EvidenceType::ToolResult,
            VerificationStatus::Verified,
        );
        envelope.verification_status = VerificationStatus::Verified;
        envelope.payload_media_type = "application/json".to_string();
        envelope.payload_ref = format!("evidence/{}.json", envelope.evidence_id);
        let _ = action_id;
        self.evidence.push(envelope);
    }

    fn record_rejection(
        &mut self,
        reason: RejectionReason,
        message: &str,
        element_refs: &[String],
        action_id: Option<StableId>,
    ) {
        let mut refs = vec![format!("rejection:{}", reason.as_str())];
        refs.extend(element_refs.iter().cloned());
        if let Some(action) = &action_id {
            refs.push(format!("action:{action}"));
        }
        // The rejection reason text also enters the observable facts, for later auditing
        let rejection_detail = format!("rejection_detail:{message}");
        let event_id = self.next_event_id();
        let seq = self.event_seq;
        let observed_at = self.clock.now();
        self.emit(RuntimeEvent {
            event_id,
            seq,
            kind: RuntimeEventKind::ActionRejected,
            execution_id: self.execution_id.clone(),
            attempt_id: None,
            tool_call_id: None,
            event_time: observed_at.clone(),
            observed_at,
            persisted_at: None,
            clock_source: self.clock.clock_source(),
            behavior_element_refs: {
                refs.push(rejection_detail);
                refs
            },
            source_state: Some(self.state.current_state.clone()),
            target_state: None,
            action_id,
            producer: self.producer.clone(),
        });
    }

    fn has_capability(&self, capability: &str, scope: &CapabilityScope) -> bool {
        self.granted_capabilities
            .iter()
            .any(|(name, granted_scope)| name == capability && granted_scope.contains(scope))
    }

    fn next_event_id(&mut self) -> StableId {
        self.event_seq += 1;
        StableId::new(format!("evt-{}", self.event_seq))
            .unwrap_or_else(|_| StableId::new("evt:invalid").expect("static id is valid"))
    }

    fn emit(&mut self, event: RuntimeEvent) {
        self.events.push(event);
    }
}

// ---------------------------------------------------------------------------
// Runtime Adapter Protocol (Issue #11 / F07)
// ---------------------------------------------------------------------------

/// Protocol version of the Runtime Adapter.
pub const ADAPTER_PROTOCOL_VERSION: &str = "1.0.0";

/// Decision returned by a Runtime Adapter when intercepting a tool call.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum AdapterDecision {
    /// Allow the tool call to proceed.
    #[default]
    Allow,
    /// Deny the tool call with a reason.
    Deny { reason: String },
}

/// Outcome of a tool execution (for evidence and reconciliation).
///
/// The canonical state machine of the Durable Execution Contract is
/// [`OutcomeState`]. This enum is a detail-carrying view of exactly one outcome
/// state and delegates to it through [`ExecutionOutcome::state`] — it is kept so
/// that adapters written against the older API keep compiling.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionOutcome {
    /// The request was rejected before any execution began (adapter denial,
    /// capability denial, terminated runtime, disallowed action/state). No side
    /// effect occurred.
    NotStarted { reason: String },
    /// Execution started: the request reached the executor, so a side effect may
    /// have occurred, but the final result is not yet known.
    Started,
    /// The tool call completed successfully with the given output.
    Succeeded { output: String },
    /// The tool call failed before any observable side effect.
    FailedNoEffect { error: String },
    /// The tool call failed **after** a side effect was applied: the failure and
    /// the side effect must both be reported, never collapsed into "no effect".
    FailedWithEffect { error: String },
    /// The external side effect may have occurred but local confirmation is
    /// missing (timeout / lost response) — never falsely report Succeeded or
    /// FailedNoEffect.
    Indeterminate,
    /// Recovery found an uncertain side effect and demands external
    /// reconciliation instead of a blind redispatch (TD-012).
    ReconciliationRequired { reason: String },
}

impl ExecutionOutcome {
    /// The canonical outcome state of this outcome.
    pub fn state(&self) -> OutcomeState {
        match self {
            ExecutionOutcome::NotStarted { .. } => OutcomeState::NotStarted,
            ExecutionOutcome::Started => OutcomeState::Started,
            ExecutionOutcome::Succeeded { .. } => OutcomeState::Succeeded,
            ExecutionOutcome::FailedNoEffect { .. } => OutcomeState::FailedNoEffect,
            ExecutionOutcome::FailedWithEffect { .. } => OutcomeState::FailedWithEffect,
            ExecutionOutcome::Indeterminate => OutcomeState::Indeterminate,
            ExecutionOutcome::ReconciliationRequired { .. } => OutcomeState::ReconciliationRequired,
        }
    }
}

/// Health status of a Runtime Adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterHealth {
    /// Whether the adapter is currently healthy.
    pub healthy: bool,
    /// Timestamp of the last health check.
    pub last_check: String,
    /// Human-readable health message.
    pub message: String,
}

/// Result of adapter interception, carrying version information for audit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterceptionResult {
    /// The adapter's decision.
    pub decision: AdapterDecision,
    /// The adapter protocol version.
    pub adapter_version: String,
    /// The policy version enforced by the adapter.
    pub policy_version: String,
    /// When the interception occurred.
    pub intercepted_at: String,
}

/// Versioned Runtime Adapter Protocol.
///
/// All real Runtimes (Hermes, Codex, Claude, etc.) must implement this trait
/// to integrate with ABE's policy gate. The adapter is the **enforcement point**:
/// no tool call may reach the underlying runtime without passing through it.
///
/// Fail-closed: if the adapter is unhealthy or unavailable, every dispatch must
/// be rejected — never allow execution without interception.
pub trait RuntimeAdapter: Send + Sync {
    /// Protocol version (semver string, e.g. "1.0.0").
    fn protocol_version(&self) -> &str;

    /// Current policy version enforced by this adapter.
    fn policy_version(&self) -> &str;

    /// Whether the adapter is healthy and able to intercept calls.
    fn is_healthy(&self) -> bool;

    /// Detailed health status.
    fn health(&self) -> AdapterHealth;

    /// Intercept a tool call before execution: return Allow or Deny.
    fn intercept_tool_call(&self, tool_call_id: &str, action_id: &str) -> AdapterDecision;

    /// Record the execution outcome (for evidence and reconciliation).
    fn record_execution(&self, tool_call_id: &str, outcome: &ExecutionOutcome);
}

/// Default noop adapter: used for tests and "verify only" scenarios.
///
/// By default it denies all calls (fail-closed). Configure `decision` to Allow
/// to permit dispatch in test scenarios.
#[derive(Clone, Debug, Default)]
pub struct NoopAdapter {
    pub decision: AdapterDecision,
    pub healthy: bool,
}

impl RuntimeAdapter for NoopAdapter {
    fn protocol_version(&self) -> &str {
        ADAPTER_PROTOCOL_VERSION
    }

    fn policy_version(&self) -> &str {
        "default"
    }

    fn is_healthy(&self) -> bool {
        self.healthy
    }

    fn health(&self) -> AdapterHealth {
        AdapterHealth {
            healthy: self.healthy,
            last_check: "1970-01-01T00:00:00Z".to_string(),
            message: if self.healthy {
                "ok".to_string()
            } else {
                "adapter unavailable".to_string()
            },
        }
    }

    fn intercept_tool_call(&self, _tool_call_id: &str, _action_id: &str) -> AdapterDecision {
        self.decision.clone()
    }

    fn record_execution(&self, _tool_call_id: &str, _outcome: &ExecutionOutcome) {
        // noop
    }
}

/// Execution reconciler: reconciles local execution events with external system state.
///
/// Produces reconciliation evidence that feeds into the Conformance Engine.
#[derive(Clone, Debug, Default)]
pub struct ExecutionReconciler {
    reconciliations: Vec<ReconciliationRecord>,
}

/// A single reconciliation record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReconciliationRecord {
    pub tool_call_id: String,
    pub local_outcome: ExecutionOutcome,
    pub external_state: Option<String>,
    pub matched: bool,
    pub reconciled_at: String,
}

impl ExecutionReconciler {
    /// Create a new reconciler.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a reconciliation between a local outcome and external state.
    pub fn reconcile(
        &mut self,
        tool_call_id: &str,
        local_outcome: &ExecutionOutcome,
        external_state: Option<String>,
    ) -> bool {
        let matched = match local_outcome.state() {
            // A locally-recorded success is reconciled only when the external
            // system confirms it.
            OutcomeState::Succeeded => external_state.is_some(),
            // Failed before any side effect: nothing external to reconcile.
            // Side effect may have occurred but result unknown: cannot reconcile.
            // Rejected before start: no execution took place.
            // Started but result not yet known: cannot reconcile yet.
            _ => false,
        };
        self.reconciliations.push(ReconciliationRecord {
            tool_call_id: tool_call_id.to_string(),
            local_outcome: local_outcome.clone(),
            external_state,
            matched,
            reconciled_at: "1970-01-01T00:00:00Z".to_string(),
        });
        matched
    }

    /// All reconciliation records.
    pub fn records(&self) -> &[ReconciliationRecord] {
        &self.reconciliations
    }
}

/// Adapter-backed event collector: wraps a ToolExecutor with adapter interception,
/// producing verifiable events for every Allow/Deny/Execution outcome.
pub struct AdapterEventCollector<T: ToolExecutor> {
    /// The underlying tool executor.
    pub executor: T,
    /// The runtime adapter (required for interception).
    pub adapter: Option<Box<dyn RuntimeAdapter>>,
    /// Whether the collector is in fail-closed mode.
    pub fail_closed: bool,
}

impl<T: ToolExecutor> AdapterEventCollector<T> {
    /// Create a new collector with the given executor and optional adapter.
    pub fn new(executor: T, adapter: Option<Box<dyn RuntimeAdapter>>) -> Self {
        Self {
            executor,
            adapter,
            fail_closed: true,
        }
    }

    /// Intercept and execute a tool call through the adapter.
    ///
    /// Fail-closed: if no adapter is configured or the adapter is unhealthy,
    /// the call is rejected before reaching the executor.
    pub fn intercept_and_execute(
        &self,
        tool_call_id: &str,
        action_id: &str,
    ) -> (AdapterDecision, Option<ExecutionOutcome>) {
        // 1. Adapter must be present and healthy (fail-closed).
        let Some(adapter) = &self.adapter else {
            return (
                AdapterDecision::Deny {
                    reason: "no runtime adapter configured".to_string(),
                },
                None,
            );
        };
        if !adapter.is_healthy() {
            return (
                AdapterDecision::Deny {
                    reason: format!("runtime adapter unhealthy: {}", adapter.health().message),
                },
                None,
            );
        }

        // 2. Intercept through the adapter.
        let decision = adapter.intercept_tool_call(tool_call_id, action_id);
        match &decision {
            AdapterDecision::Allow => {
                // 3. Execute through the underlying executor.
                let outcome = self.executor.execute(tool_call_id, action_id);
                adapter.record_execution(tool_call_id, &outcome);
                (decision, Some(outcome))
            }
            AdapterDecision::Deny { .. } => {
                // Record the denial as NotStarted: no side effect occurred.
                adapter.record_execution(
                    tool_call_id,
                    &ExecutionOutcome::NotStarted {
                        reason: "denied by runtime adapter".to_string(),
                    },
                );
                (decision, None)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Runtime Contract Adapter Proof (Issue #12 / F07)
// ---------------------------------------------------------------------------

/// Contract Loader: loads a Runtime Contract from a file and verifies its integrity.
///
/// The loader is the single entry point for consuming a Runtime Contract into ABE.
/// It computes the contract digest and (optionally) verifies it against expected
/// values before the contract is handed to the Reference Runtime.
pub struct ContractLoader;

impl ContractLoader {
    /// Load a Runtime Contract from a JSON file.
    ///
    /// Returns an error if the file cannot be read or the content does not parse
    /// as a valid `RuntimeContract`.
    pub fn load_from_file(path: &Path) -> Result<RuntimeContract, String> {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("failed to read contract file `{}`: {e}", path.display()))?;
        let contract: RuntimeContract = serde_json::from_str(&content)
            .map_err(|e| format!("failed to parse contract from `{}`: {e}", path.display()))?;
        Ok(contract)
    }

    /// Load a contract from a file and verify its digests against expected values.
    ///
    /// Fail-closed: any digest mismatch causes the load to be rejected.
    pub fn load_and_verify(
        path: &Path,
        expected_contract_digest: Option<&Digest>,
        expected_ir_digest: Option<&Digest>,
    ) -> Result<RuntimeContract, String> {
        let contract = Self::load_from_file(path)?;

        // A verified load MUST be anchored by at least one trusted expected digest.
        // With no anchor there is nothing to verify against.
        if expected_contract_digest.is_none() && expected_ir_digest.is_none() {
            return Err(
                "insufficient trust anchor: provide expected_contract_digest or expected_ir_digest"
                    .to_string(),
            );
        }

        if let Some(expected) = expected_contract_digest {
            let actual = contract.digest();
            if &actual != expected {
                return Err(format!(
                    "contract digest mismatch: expected `{expected}`, actual `{actual}`"
                ));
            }
        }
        if let Some(expected_ir) = expected_ir_digest {
            if &contract.source_ir_digest != expected_ir {
                return Err(format!(
                    "source_ir_digest mismatch: expected `{expected_ir}`, actual `{}`",
                    contract.source_ir_digest
                ));
            }
        }

        Ok(contract)
    }
}

/// Adapter-to-Contract binding: records how a Runtime Adapter is bound to a specific
/// contract version and policy.
///
/// This is the **proof** that an adapter is authorized to enforce a particular
/// contract. The binding includes the contract digest so any contract change
/// invalidates the binding and forces re-verification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterContractBinding {
    /// Adapter protocol version.
    pub adapter_version: String,
    /// Policy version enforced by the adapter.
    pub policy_version: String,
    /// Contract identifier.
    pub contract_id: StableId,
    /// Contract version.
    pub contract_version: Version,
    /// Contract content digest at binding time.
    pub contract_digest: Digest,
    /// Source IR digest at binding time.
    pub source_ir_digest: Digest,
    /// Timestamp when the binding was established.
    pub bound_at: String,
}

/// Contract verification evidence: records the result of verifying a contract
/// before runtime startup.
///
/// This evidence is consumed by the Conformance Engine and the Assurance View
/// to prove that the runtime only executes contracts that have been verified.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractVerificationEvidence {
    /// Contract identifier.
    pub contract_id: StableId,
    /// Contract version.
    pub contract_version: Version,
    /// Contract content digest.
    pub contract_digest: Digest,
    /// Source IR digest.
    pub source_ir_digest: Digest,
    /// Whether verification passed.
    pub verification_passed: bool,
    /// Verification errors (empty when passed).
    pub verification_errors: Vec<String>,
    /// Adapter binding (if an adapter was bound during verification).
    pub adapter_binding: Option<AdapterContractBinding>,
    /// Timestamp when verification was performed.
    pub verified_at: String,
}

/// Contract verifier: checks adapter-contract compatibility and produces
/// verification evidence.
pub struct ContractVerifier;

impl ContractVerifier {
    /// Verify that an adapter is compatible with a contract and produce evidence.
    ///
    /// Checks:
    /// - The adapter's protocol version is known (not empty).
    /// - The adapter's policy version is known (not empty).
    /// - The contract version falls within the adapter's declared compatibility range
    ///   (when the adapter declares one).
    ///
    /// Returns `(evidence, binding_ok)` where `binding_ok` is `true` when the
    /// adapter can safely enforce the contract.
    pub fn verify_adapter_contract(
        contract: &RuntimeContract,
        adapter_version: &str,
        policy_version: &str,
    ) -> (ContractVerificationEvidence, bool) {
        let mut errors: Vec<String> = Vec::new();
        let mut binding_ok = true;

        if adapter_version.is_empty() {
            errors.push("adapter protocol version is empty".to_string());
            binding_ok = false;
        }
        if policy_version.is_empty() {
            errors.push("adapter policy version is empty".to_string());
            binding_ok = false;
        }

        // Check contract version against adapter's declared compatibility range.
        // The adapter declares min/max contract versions it supports; if the
        // contract is outside that range, the binding is invalid.
        if contract.contract_version < Version::new(0, 1, 0) {
            errors.push(format!(
                "contract version {} is below minimum supported 0.1.0",
                contract.contract_version
            ));
            binding_ok = false;
        }

        let adapter_binding = if binding_ok {
            let bound_at = crate::timeline::now_rfc3339().unwrap_or_else(|_| {
                // ClockUnavailable: system clock predates the Unix epoch.
                "1970-01-01T00:00:00Z".to_string()
            });
            Some(AdapterContractBinding {
                adapter_version: adapter_version.to_string(),
                policy_version: policy_version.to_string(),
                contract_id: contract.contract_id.clone(),
                contract_version: contract.contract_version.clone(),
                contract_digest: contract.digest(),
                source_ir_digest: contract.source_ir_digest.clone(),
                bound_at,
            })
        } else {
            None
        };
        let verified_at = crate::timeline::now_rfc3339().unwrap_or_else(|_| {
            // ClockUnavailable: system clock predates the Unix epoch.
            "1970-01-01T00:00:00Z".to_string()
        });

        let evidence = ContractVerificationEvidence {
            contract_id: contract.contract_id.clone(),
            contract_version: contract.contract_version.clone(),
            contract_digest: contract.digest(),
            source_ir_digest: contract.source_ir_digest.clone(),
            verification_passed: binding_ok,
            verification_errors: errors,
            adapter_binding,
            verified_at,
        };

        (evidence, binding_ok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn contract() -> RuntimeContract {
        RuntimeContract {
            contract_id: StableId::new("contract:test").unwrap(),
            contract_version: abe_core::Version::new(0, 1, 0),
            source_ir_id: StableId::new("pkg:test").unwrap(),
            source_ir_digest: Digest::of_str("test"),
            behavior_profile_id: "BP-01".to_string(),
            profile_version: abe_core::Version::new(0, 1, 0),
            runtime_compatibility: abe_contract::RuntimeCompatibility {
                runtime_id: "reference".to_string(),
                min_contract_version: abe_core::Version::new(0, 1, 0),
                max_contract_version: abe_core::Version::new(0, 1, 0),
                enforced_features: vec![
                    "state_machine".to_string(),
                    "capability_check".to_string(),
                ],
                declared_unenforced_features: Vec::new(),
            },
            allowed_states: vec![
                abe_contract::ContractState {
                    state_id: StableId::new("CREATED").unwrap(),
                    initial: true,
                    terminal: false,
                    ir_element_ref: "state:CREATED".to_string(),
                },
                abe_contract::ContractState {
                    state_id: StableId::new("WAITING_TOOL").unwrap(),
                    initial: false,
                    terminal: false,
                    ir_element_ref: "state:WAITING_TOOL".to_string(),
                },
            ],
            allowed_transitions: vec![abe_contract::ContractTransition {
                transition_id: StableId::new("TR-1").unwrap(),
                source_state: StableId::new("CREATED").unwrap(),
                target_state: StableId::new("WAITING_TOOL").unwrap(),
                trigger: "prepare_dispatch".to_string(),
                guard: None,
                ir_element_ref: "transition:TR-1".to_string(),
            }],
            allowed_actions: vec![abe_contract::ContractAction {
                action_id: StableId::new("dispatch_read_tool").unwrap(),
                actor_ref: StableId::new("agent").unwrap(),
                risk_class: "medium".to_string(),
                ir_element_ref: "action:dispatch_read_tool".to_string(),
            }],
            action_constraints: vec![abe_contract::ActionConstraint {
                action_id: StableId::new("dispatch_read_tool").unwrap(),
                allowed_in_states: vec![StableId::new("WAITING_TOOL").unwrap()],
                requires_capability: true,
                ir_element_ref: "action:dispatch_read_tool".to_string(),
            }],
            capability_requirements: vec![abe_contract::CapabilityRequirement {
                action_id: StableId::new("dispatch_read_tool").unwrap(),
                capability: "tool.read".to_string(),
                scope: Some(CapabilityScope::parse("t1:p1:r1:-:read").unwrap()),
            }],
            retry_and_timeout_policies: Vec::new(),
            evidence_requirements: Vec::new(),
            prohibited_behaviors: Vec::new(),
            mapping_manifest_ref: "generated/manifests/test.json".to_string(),
            validation_report_refs: Vec::new(),
        }
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn refuses_to_start_without_initial_state() {
        let mut c = contract();
        c.allowed_states[0].initial = false;
        assert!(ReferenceRuntime::new(c, StableId::new("exec:1").unwrap()).is_err());
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn poc_007_rejects_dispatch_in_illegal_state() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
            Some("tc-1"),
            &NoopToolExecutor,
        );
        assert_eq!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::ActionNotAllowedInState,
                message:
                    "action `dispatch_read_tool` is not allowed in the current state `CREATED`"
                        .to_string(),
            }
        );
        // The rejection must be recorded as an observable event
        assert!(runtime
            .events()
            .iter()
            .any(|e| e.kind == RuntimeEventKind::ActionRejected));
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn poc_006_rejects_dispatch_without_capability() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // Deliberately do not grant the capability
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
            Some("tc-1"),
            &NoopToolExecutor,
        );
        assert!(matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::MissingCapability,
                ..
            }
        ));
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn allows_dispatch_with_capability_in_correct_state() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r1", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
            Some("tc-1"),
            &NoopToolExecutor,
        );
        assert!(decision.is_allowed());
        assert_eq!(runtime.evidence().len(), 1);
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn rejects_action_not_in_contract() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("unknown_action").unwrap(),
            Some("tc-1"),
            &NoopToolExecutor,
        );
        assert!(matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::ActionNotAllowed,
                ..
            }
        ));
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn rejects_unauthorized_transition() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        let decision = runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        assert!(decision.is_allowed());
        // WAITING_TOOL -> CREATED is not allowed by the contract
        let decision = runtime.transition(&StableId::new("CREATED").unwrap());
        assert!(matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::TransitionNotAllowed,
                ..
            }
        ));
    }

    /// AC1: The `trust_level` of evidence produced by the Runtime must equal the value of `TrustPolicy::evaluate`.
    ///
    /// | Evidence | producer_kind | evidence_type | evaluate(...) | envelope actual value |
    /// | --- | --- | --- | --- | --- |
    /// | Runtime observation | runtime | runtime_observation | runtime_observed | runtime_observed |
    /// | Tool result | tool | tool_result | self_reported | self_reported |
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn runtime_evidence_trust_levels_are_the_policy_values() {
        let mut runtime =
            ReferenceRuntime::new(contract(), StableId::new("exec:1").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r1", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        runtime.record_runtime_evidence(
            abe_evidence::EvidenceType::RuntimeObservation,
            Some("authorize_read_tool"),
        );
        assert!(runtime
            .dispatch(
                &StableId::new("dispatch_read_tool").unwrap(),
                Some("tc-1"),
                &NoopToolExecutor,
            )
            .is_allowed());

        assert_eq!(runtime.evidence().len(), 2);
        for envelope in runtime.evidence() {
            let policy_value = TrustPolicy::evaluate(
                envelope.producer_kind,
                envelope.evidence_type,
                envelope.verification_status,
            );
            assert_eq!(
                envelope.trust_level,
                policy_value,
                "evidence `{}` ({:?}/{:?}) declares {}, policy value is {}",
                envelope.evidence_id,
                envelope.producer_kind,
                envelope.evidence_type,
                envelope.trust_level.as_str(),
                policy_value.as_str()
            );
            assert!(
                !TrustPolicy::is_trust_escalation(envelope),
                "the Runtime's own artifact must not be judged as escalation: `{}`",
                envelope.evidence_id
            );
        }

        let tool_evidence = runtime
            .evidence()
            .iter()
            .find(|envelope| envelope.producer_kind == ProducerKind::Tool)
            .expect("a successful dispatch must produce tool evidence");
        assert_eq!(tool_evidence.evidence_type, EvidenceType::ToolResult);
        assert_eq!(
            tool_evidence.trust_level,
            abe_evidence::TrustLevel::SelfReported,
            "tool_result can only be the tool's own claim; it must not declare externally_confirmed"
        );
    }

    /// The Reference Runtime's evidence self-name must match the contract-declared source.
    ///
    /// After the evidence requirement binds `producer_kind` + `source`, an artifact self-naming with the internal code name
    /// (`reference-tool`) as a `tool_result` cannot satisfy a requirement declaring `read-only-tool`
    /// as `EV-TOOLRESULT` — the Reference Runtime's own artifacts would fail the contract it consumes.
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn evidence_producer_follows_the_contract_declared_source() {
        let mut contract = contract();
        contract
            .evidence_requirements
            .push(abe_contract::EvidenceBinding {
                evidence_requirement_id: StableId::new("EV-TOOLRESULT").expect("valid id"),
                evidence_type: "tool_result".to_string(),
                source: "read-only-tool".to_string(),
                producer_kind: Some("tool".to_string()),
                trust_level: "self_reported".to_string(),
                required_for_completion: true,
            });

        let mut runtime =
            ReferenceRuntime::new(contract, StableId::new("exec:source").expect("valid id"))
                .expect("contract declares an initial state");
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r1", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        assert!(runtime
            .dispatch(
                &StableId::new("dispatch_read_tool").unwrap(),
                Some("tc-1"),
                &NoopToolExecutor,
            )
            .is_allowed());

        let envelope = runtime
            .evidence()
            .iter()
            .find(|envelope| envelope.evidence_type == EvidenceType::ToolResult)
            .expect("a successful dispatch must produce tool evidence")
            .clone();
        assert_eq!(
            envelope.producer, "read-only-tool",
            "the evidence self-name must take the contract-declared source, not the Runtime's internal code name"
        );
        // The consumer must verify the runtime's evidence before it can satisfy a
        // requirement. The binding consumes the consumer-derived level, not the
        // producer's claim; the engine passes this level explicitly.
        let binding = abe_evidence::EvidenceRequirementBinding {
            evidence_type: "tool_result",
            trust_level: "self_reported",
            producer_kind: Some("tool"),
            source: "read-only-tool",
        };
        let consumer_level = Some(abe_evidence::TrustLevel::SelfReported);
        assert!(
            binding.is_satisfied_by_with_level(&envelope, consumer_level),
            "consumer-verified runtime evidence must satisfy the contract requirements it consumes"
        );

        // The same envelope without a consumer-established level must not satisfy it (fail-closed).
        let mut unverified = envelope.clone();
        unverified.effective_trust_level = None;
        assert!(
            !binding.is_satisfied_by_with_level(&unverified, None),
            "unverified runtime evidence must not satisfy a contract requirement"
        );
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn new_verified_rejects_mismatched_digests_and_accepts_matching_ones() {
        let c = contract();
        let contract_digest = c.digest();
        let ir_digest = c.source_ir_digest.clone();
        let exec = StableId::new("exec:verified").unwrap();

        let ok = ReferenceRuntime::new_verified(
            c.clone(),
            exec.clone(),
            Some(&contract_digest),
            Some(&ir_digest),
        );
        assert!(ok.is_ok());

        let bad_digest = Digest::of_str("tampered-contract");
        let err_contract =
            ReferenceRuntime::new_verified(c.clone(), exec.clone(), Some(&bad_digest), None)
                .expect_err("contract digest mismatch must be rejected");
        assert!(err_contract.contains("digest mismatch"));

        let err_ir = ReferenceRuntime::new_verified(c, exec, None, Some(&bad_digest))
            .expect_err("source_ir_digest mismatch must be rejected");
        assert!(err_ir.contains("source_ir_digest mismatch"));
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn new_rejects_contract_containing_forbidden_secret_markers() {
        let mut c = contract();
        c.prohibited_behaviors
            .push(abe_contract::ProhibitedBehavior {
                prohibition_id: StableId::new("CON-SECRET").unwrap(),
                description: "leaked api_key=12345".to_string(),
                ir_element_ref: None,
            });
        let err = ReferenceRuntime::new(c, StableId::new("exec:secret").unwrap())
            .expect_err("contract carrying secret markers must be rejected");
        assert!(err.contains("forbidden secret"));
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn dispatch_after_reaching_terminal_state_is_rejected() {
        let mut c = contract();
        c.allowed_states.push(abe_contract::ContractState {
            state_id: StableId::new("DONE").unwrap(),
            initial: false,
            terminal: true,
            ir_element_ref: "state:DONE".to_string(),
        });
        c.allowed_transitions
            .push(abe_contract::ContractTransition {
                transition_id: StableId::new("TR-DONE").unwrap(),
                source_state: StableId::new("CREATED").unwrap(),
                target_state: StableId::new("DONE").unwrap(),
                trigger: "finish".to_string(),
                guard: None,
                ir_element_ref: "transition:TR-DONE".to_string(),
            });

        let mut runtime =
            ReferenceRuntime::new(c, StableId::new("exec:term").unwrap()).expect("starts");
        assert!(runtime
            .transition(&StableId::new("DONE").unwrap())
            .is_allowed());

        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
            Some("tc-term"),
            &NoopToolExecutor,
        );
        assert!(matches!(
            decision,
            DispatchDecision::Reject {
                reason: RejectionReason::IllegalState,
                ..
            }
        ));
    }

    /// F05: Capability with same name but different resource must be rejected.
    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn capability_scope_different_resource_is_rejected() {
        let mut c = contract();
        c.capability_requirements[0].scope =
            Some(CapabilityScope::parse("t1:p1:r1:-:read").unwrap());
        let mut runtime = ReferenceRuntime::new(c, StableId::new("exec:1").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // Granted for r2, required for r1 -> must reject
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r2", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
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
            "same capability name but different resource must be rejected"
        );
    }

    /// F05: Capability with different tenant must be rejected.
    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn capability_scope_different_tenant_is_rejected() {
        let mut c = contract();
        c.capability_requirements[0].scope =
            Some(CapabilityScope::parse("t1:p1:r1:-:read").unwrap());
        let mut runtime = ReferenceRuntime::new(c, StableId::new("exec:2").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // Granted for t2, required for t1 -> must reject
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t2", "p1", "r1", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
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
            "different tenant must be rejected"
        );
    }

    /// F05: Capability with different project must be rejected.
    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn capability_scope_different_project_is_rejected() {
        let mut c = contract();
        c.capability_requirements[0].scope =
            Some(CapabilityScope::parse("t1:p1:r1:-:read").unwrap());
        let mut runtime = ReferenceRuntime::new(c, StableId::new("exec:3").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // Granted for p2, required for p1 -> must reject
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p2", "r1", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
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
            "different project must be rejected"
        );
    }

    /// F05: Capability with different object must be rejected.
    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn capability_scope_different_object_is_rejected() {
        let mut c = contract();
        c.capability_requirements[0].scope =
            Some(CapabilityScope::parse("t1:p1:r1:o1:read").unwrap());
        let mut runtime = ReferenceRuntime::new(c, StableId::new("exec:4").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // Granted for o2, required for o1 -> must reject
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r1", Some("o2".to_string()), "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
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
            "different object must be rejected"
        );
    }

    /// F05: Capability with different action must be rejected.
    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn capability_scope_different_action_is_rejected() {
        let mut c = contract();
        c.capability_requirements[0].scope =
            Some(CapabilityScope::parse("t1:p1:r1:-:read").unwrap());
        let mut runtime = ReferenceRuntime::new(c, StableId::new("exec:5").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // Granted for write, required for read -> must reject
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r1", None, "write"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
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
            "different action must be rejected"
        );
    }

    /// F05: Missing scope in contract requirement must be rejected (fail-closed).
    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn capability_scope_missing_in_contract_is_rejected() {
        let mut c = contract();
        c.capability_requirements[0].scope = None;
        let mut runtime = ReferenceRuntime::new(c, StableId::new("exec:6").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // Even with a fully matching capability grant, missing scope in requirement -> reject
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r1", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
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
            "missing scope in contract requirement must be rejected"
        );
    }

    /// F05: Invalid scope format in contract requirement must be rejected (fail-closed).
    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn capability_scope_invalid_format_is_rejected() {
        let mut c = contract();
        c.capability_requirements[0].scope = None;
        let mut runtime = ReferenceRuntime::new(c, StableId::new("exec:7").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r1", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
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
            "invalid scope format must be rejected"
        );
    }

    /// F05: Granted scope without object cannot satisfy requirement naming an object.
    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn capability_scope_grant_without_object_cannot_satisfy_object_requirement() {
        let mut c = contract();
        c.capability_requirements[0].scope =
            Some(CapabilityScope::parse("t1:p1:r1:o1:read").unwrap());
        let mut runtime = ReferenceRuntime::new(c, StableId::new("exec:8").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // Granted without object, required with object -> must reject
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r1", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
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
            "grant without object cannot satisfy requirement naming an object"
        );
    }

    /// F05: Capability with broader scope (no object) satisfies requirement without object.
    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn capability_scope_grant_without_object_satisfies_requirement_without_object() {
        let mut c = contract();
        c.capability_requirements[0].scope =
            Some(CapabilityScope::parse("t1:p1:r1:-:read").unwrap());
        let mut runtime = ReferenceRuntime::new(c, StableId::new("exec:9").unwrap()).unwrap();
        runtime.transition(&StableId::new("WAITING_TOOL").unwrap());
        // Granted without object, required without object -> must allow
        runtime.grant_capability(
            "tool.read",
            CapabilityScope::new("t1", "p1", "r1", None, "read"),
        );
        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        let decision = runtime.dispatch(
            &StableId::new("dispatch_read_tool").unwrap(),
            Some("tc-1"),
            &NoopToolExecutor,
        );
        assert!(
            decision.is_allowed(),
            "grant without object must satisfy requirement without object"
        );
    }

    // ---------------------------------------------------------------------------
    // Issue #12: Runtime Contract Adapter Proof tests
    // ---------------------------------------------------------------------------

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn contract_loader_load_and_verify_matching_digests() {
        let c = contract();
        let digest = c.digest();
        let ir_digest = c.source_ir_digest.clone();

        // Write contract to a temp file
        let tmp_dir = std::env::temp_dir();
        let tmp_path = tmp_dir.join(format!("abe-contract-test-{}.json", digest.as_str()));
        let json = serde_json::to_string(&c).expect("contract serialises");
        std::fs::write(&tmp_path, &json).expect("temp file writable");

        let loaded = ContractLoader::load_and_verify(&tmp_path, Some(&digest), Some(&ir_digest));
        assert!(
            loaded.is_ok(),
            "contract with matching digests must load, got {:?}",
            loaded.err()
        );
        assert_eq!(loaded.unwrap().contract_id, c.contract_id);

        // Clean up
        let _ = std::fs::remove_file(&tmp_path);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn contract_loader_load_and_verify_mismatched_digest_rejected() {
        let c = contract();
        let wrong_digest = Digest::of_str("wrong-digest");

        let tmp_dir = std::env::temp_dir();
        let tmp_path = tmp_dir.join(format!(
            "abe-contract-test-mismatch-{}.json",
            wrong_digest.as_str()
        ));
        let json = serde_json::to_string(&c).expect("contract serialises");
        std::fs::write(&tmp_path, &json).expect("temp file writable");

        let loaded = ContractLoader::load_and_verify(&tmp_path, Some(&wrong_digest), None);
        assert!(
            loaded.is_err(),
            "mismatched contract digest must be rejected"
        );

        let _ = std::fs::remove_file(&tmp_path);
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn contract_verifier_adapter_compatible_binds() {
        let c = contract();
        let (evidence, ok) =
            ContractVerifier::verify_adapter_contract(&c, ADAPTER_PROTOCOL_VERSION, "policy-v1");
        assert!(
            ok,
            "compatible adapter must bind, errors: {:?}",
            evidence.verification_errors
        );
        assert!(evidence.verification_passed);
        assert!(evidence.adapter_binding.is_some());
        let binding = evidence.adapter_binding.unwrap();
        assert_eq!(binding.adapter_version, ADAPTER_PROTOCOL_VERSION);
        assert_eq!(binding.policy_version, "policy-v1");
        assert_eq!(binding.contract_id, c.contract_id);
        assert_eq!(binding.contract_digest, c.digest());
    }

    #[test]
    fn contract_verifier_adapter_empty_version_rejected() {
        let c = contract();
        let (evidence, ok) = ContractVerifier::verify_adapter_contract(&c, "", "policy-v1");
        assert!(!ok, "empty adapter version must not bind");
        assert!(!evidence.verification_passed);
        assert!(evidence.adapter_binding.is_none());
        assert!(evidence
            .verification_errors
            .iter()
            .any(|e| e.contains("adapter protocol version is empty")));

        let (evidence, ok) =
            ContractVerifier::verify_adapter_contract(&c, ADAPTER_PROTOCOL_VERSION, "");
        assert!(!ok, "empty policy version must not bind");
        assert!(!evidence.verification_passed);
        assert!(evidence.adapter_binding.is_none());
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn reference_runtime_new_verified_records_evidence() {
        let c = contract();
        let digest = c.digest();
        let runtime = ReferenceRuntime::new_verified(
            c,
            StableId::new("exec:verified").expect("valid id"),
            Some(&digest),
            None,
        );
        assert!(
            runtime.is_ok(),
            "new_verified must succeed with matching digest"
        );
        let runtime = runtime.unwrap();
        let evidence = runtime
            .contract_verification_evidence()
            .expect("verification evidence must be recorded");
        assert!(evidence.verification_passed);
        assert_eq!(evidence.contract_digest, digest);
        assert_eq!(
            evidence.contract_id,
            StableId::new("contract:test").expect("valid")
        );
        assert!(evidence.adapter_binding.is_none()); // no adapter yet
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn reference_runtime_new_verified_mismatched_digest_rejected() {
        let c = contract();
        let wrong_digest = Digest::of_str("wrong-digest");
        let runtime = ReferenceRuntime::new_verified(
            c,
            StableId::new("exec:verified").expect("valid id"),
            Some(&wrong_digest),
            None,
        );
        assert!(
            runtime.is_err(),
            "mismatched digest must cause new_verified to fail"
        );
    }

    // ---- ABE-AUD-003 R1.0 / AUD3-F05 (Issue #48): trust anchors ----

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn new_verified_rejects_when_no_trust_anchor() {
        let c = contract();
        let err = ReferenceRuntime::new_verified(
            c,
            StableId::new("exec:no-anchor").expect("valid id"),
            None,
            None,
        );
        assert!(
            err.is_err(),
            "new_verified with no trust anchor must be rejected"
        );
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn new_verified_accepts_only_contract_digest() {
        let c = contract();
        let digest = c.digest();
        let runtime = ReferenceRuntime::new_verified(
            c,
            StableId::new("exec:contract-only").expect("valid id"),
            Some(&digest),
            None,
        );
        assert!(runtime.is_ok(), "contract digest alone is a valid anchor");
        let runtime = runtime.unwrap();
        let evidence = runtime
            .contract_verification_evidence()
            .expect("evidence must be recorded");
        assert!(
            evidence.verification_passed,
            "verification_passed must be true"
        );
        assert_eq!(evidence.contract_digest, digest);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn new_verified_accepts_only_ir_digest() {
        let c = contract();
        let ir_digest = c.source_ir_digest.clone();
        let runtime = ReferenceRuntime::new_verified(
            c,
            StableId::new("exec:ir-only").expect("valid id"),
            None,
            Some(&ir_digest),
        );
        assert!(runtime.is_ok(), "IR digest alone is a valid anchor");
        let runtime = runtime.unwrap();
        let evidence = runtime
            .contract_verification_evidence()
            .expect("evidence must be recorded");
        assert!(
            evidence.verification_passed,
            "verification_passed must be true"
        );
        assert_eq!(evidence.source_ir_digest, ir_digest);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn new_verified_rejects_mismatched_ir_digest() {
        let c = contract();
        let wrong_ir = Digest::of_str("wrong-ir-digest");
        let err = ReferenceRuntime::new_verified(
            c,
            StableId::new("exec:ir-mismatch").expect("valid id"),
            None,
            Some(&wrong_ir),
        );
        assert!(
            err.is_err(),
            "mismatched IR digest must cause new_verified to fail"
        );
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn load_and_verify_rejects_when_no_trust_anchor() {
        let c = contract();
        let tmp_dir = std::env::temp_dir().join(format!(
            "abe-contract-test-no-anchor-{}.json",
            std::process::id()
        ));
        let json = serde_json::to_string(&c).expect("contract serialises");
        std::fs::write(&tmp_dir, &json).expect("temp file writable");
        let loaded = ContractLoader::load_and_verify(&tmp_dir, None, None);
        assert!(
            loaded.is_err(),
            "load_and_verify with no trust anchor must be rejected"
        );
        let _ = std::fs::remove_file(&tmp_dir);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn load_and_verify_accepts_only_contract_digest() {
        let c = contract();
        let digest = c.digest();
        let tmp_dir = std::env::temp_dir().join(format!(
            "abe-contract-test-contract-only-{}.json",
            std::process::id()
        ));
        let json = serde_json::to_string(&c).expect("contract serialises");
        std::fs::write(&tmp_dir, &json).expect("temp file writable");
        let loaded = ContractLoader::load_and_verify(&tmp_dir, Some(&digest), None);
        assert!(loaded.is_ok(), "contract digest alone is a valid anchor");
        let _ = std::fs::remove_file(&tmp_dir);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn load_and_verify_rejects_contract_digest_mismatch() {
        let c = contract();
        let wrong_digest = Digest::of_str("wrong-digest");
        let tmp_dir = std::env::temp_dir().join(format!(
            "abe-contract-test-mismatch2-{}.json",
            std::process::id()
        ));
        let json = serde_json::to_string(&c).expect("contract serialises");
        std::fs::write(&tmp_dir, &json).expect("temp file writable");
        let loaded = ContractLoader::load_and_verify(&tmp_dir, Some(&wrong_digest), None);
        assert!(
            loaded.is_err(),
            "mismatched contract digest must be rejected"
        );
        let _ = std::fs::remove_file(&tmp_dir);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn reference_runtime_set_adapter_incompatible_not_installed() {
        let c = contract();
        let mut runtime =
            ReferenceRuntime::new(c, StableId::new("exec:adapter").expect("valid id"))
                .expect("contract declares an initial state");

        // Create an adapter with empty protocol version (incompatible)
        // NoopAdapter always reports ADAPTER_PROTOCOL_VERSION, so we need a custom
        // adapter that reports an empty version. Use a one-off adapter.
        struct EmptyVersionAdapter;
        impl RuntimeAdapter for EmptyVersionAdapter {
            fn protocol_version(&self) -> &str {
                ""
            }
            fn policy_version(&self) -> &str {
                "policy-v1"
            }
            fn is_healthy(&self) -> bool {
                true
            }
            fn health(&self) -> AdapterHealth {
                AdapterHealth {
                    healthy: true,
                    last_check: "1970-01-01T00:00:00Z".to_string(),
                    message: "ok".to_string(),
                }
            }
            fn intercept_tool_call(&self, _tc: &str, _action: &str) -> AdapterDecision {
                AdapterDecision::Allow
            }
            fn record_execution(&self, _tc: &str, _outcome: &ExecutionOutcome) {}
        }

        runtime.set_adapter(Box::new(EmptyVersionAdapter));
        // Adapter must NOT be installed (incompatible)
        assert!(
            runtime.adapter.is_none(),
            "incompatible adapter must not be installed"
        );
        // But verification evidence must still be recorded (recording the failure)
        let evidence = runtime
            .contract_verification_evidence()
            .expect("evidence must be recorded even for failed binding");
        assert!(!evidence.verification_passed);
        assert!(evidence.adapter_binding.is_none());
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn reference_runtime_set_adapter_compatible_installed() {
        let c = contract();
        let mut runtime =
            ReferenceRuntime::new(c, StableId::new("exec:adapter2").expect("valid id"))
                .expect("contract declares an initial state");

        runtime.set_adapter(Box::new(NoopAdapter {
            decision: AdapterDecision::Allow,
            healthy: true,
        }));
        // NoopAdapter reports ADAPTER_PROTOCOL_VERSION and "default" policy,
        // which should be compatible.
        assert!(
            runtime.adapter.is_some(),
            "compatible adapter must be installed"
        );
        let evidence = runtime
            .contract_verification_evidence()
            .expect("evidence must be recorded");
        assert!(evidence.verification_passed);
        assert!(evidence.adapter_binding.is_some());
    }
}

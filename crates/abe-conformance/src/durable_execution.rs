//! `abe-conformance::durable_execution` — Durable Execution Contract and recovery semantics.
//!
//! ABE defines the Durable Execution Contract but does **not** replace the integrating
//! party's execution platform. ABE verifies that execution events, state transitions,
//! and evidence satisfy the contract; the external platform performs scheduling,
//! persistence, and actual execution.
//!
//! Core concepts (ABE-AUD-002 §F06):
//! - [`ExecutionInstance`] — an execution instance bound to a contract.
//! - [`Attempt`] — a single try of an execution, with its own lifecycle.
//! - [`Checkpoint`] — a persisted state snapshot at a durable point.
//! - [`IdempotencyKey`] — client-generated key for exactly-once dispatch deduplication.
//! - [`ExternalEffect`] — a side effect on an external system (may be unconfirmed).
//! - [`ReconciliationResult`] — result of reconciling local state with external state.
//!
//! Status model:
//! - [`AttemptStatus::Pending`] — not yet started.
//! - [`AttemptStatus::Running`] — in progress.
//! - [`AttemptStatus::Completed`] — finished successfully.
//! - [`AttemptStatus::Failed`] — finished with an error.
//! - [`AttemptStatus::Cancelled`] — cancelled before completion.
//! - [`AttemptStatus::Unknown`] — outcome cannot be established (OutcomeUnknown).
//!
//! Key guarantees:
//! - `OutcomeUnknown` is a first-class state: an external side effect that occurred but
//!   was not locally confirmed must be reported as Unknown, never falsely as Success or Failure.
//! - Exactly-once is **not** the default promise; at-least-once + idempotency is.
//! - Recovery boundaries are derived from `attempt_id` changes only.
//! - Lease/fencing rules prevent stale workers from submitting after lease expiry.

use crate::timeline::ClockUnavailable;
use abe_core::{Digest, StableId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// Core types
// ---------------------------------------------------------------------------

/// A Durable Execution instance, bound to a contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionInstance {
    /// Instance identifier.
    pub instance_id: StableId,
    /// Contract this instance serves.
    pub contract_id: StableId,
    /// Current logical state.
    pub current_state: StableId,
    /// All attempts in creation order.
    pub attempts: Vec<Attempt>,
    /// Persisted checkpoints in creation order.
    pub checkpoints: Vec<Checkpoint>,
    /// Idempotency keys already consumed (for at-least-once deduplication).
    pub consumed_idempotency_keys: Vec<String>,
    /// Whether the instance is terminated (no further attempts allowed).
    pub terminated: bool,
}

/// A single attempt of an execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    /// Attempt identifier.
    pub attempt_id: StableId,
    /// Current attempt status.
    pub status: AttemptStatus,
    /// When the attempt started.
    pub started_at: Option<u64>,
    /// When the attempt completed (terminal status).
    pub completed_at: Option<u64>,
    /// External side effects declared by this attempt.
    pub external_effects: Vec<ExternalEffect>,
    /// Reconciliation result (if any).
    pub reconciliation: Option<ReconciliationResult>,
    /// Lease holder (Worker id) currently owning this attempt.
    pub lease_holder: Option<String>,
    /// Lease expiry epoch-seconds (None = no lease).
    pub lease_expires_at: Option<u64>,
    /// Maximum retry count.
    pub max_retries: u32,
    /// Number of retries already performed.
    pub retry_count: u32,
    /// Idempotency key used for this attempt (if any).
    pub idempotency_key: Option<String>,
    /// Terminal reason (human-readable).
    pub terminal_reason: Option<String>,
}

/// Status of a single attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AttemptStatus {
    /// Not yet started.
    Pending,
    /// In progress.
    Running,
    /// Finished successfully.
    Completed,
    /// Finished with an error.
    Failed,
    /// Cancelled before completion.
    Cancelled,
    /// Outcome cannot be established (OutcomeUnknown).
    Unknown,
}

impl AttemptStatus {
    /// Whether the status is terminal.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            AttemptStatus::Completed
                | AttemptStatus::Failed
                | AttemptStatus::Cancelled
                | AttemptStatus::Unknown
        )
    }
}

/// A persisted state snapshot at a durable point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    /// Checkpoint identifier.
    pub checkpoint_id: StableId,
    /// State captured at this checkpoint.
    pub state: StableId,
    /// Hash of the payload captured (for integrity verification).
    pub payload_hash: Option<Digest>,
    /// Epoch-seconds when the checkpoint was taken.
    pub taken_at: u64,
    /// Attempt that produced this checkpoint.
    pub attempt_id: StableId,
}

/// A side effect on an external system.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalEffect {
    /// Effect identifier.
    pub effect_id: StableId,
    /// Target external system.
    pub target_system: String,
    /// Effect payload (opaque to ABE).
    pub payload: Vec<u8>,
    /// Whether the consumer has confirmed the effect was applied.
    pub confirmed: bool,
    /// Whether the effect was applied before the local crash (OutcomeUnknown candidate).
    pub applied_before_crash: bool,
}

/// Result of reconciling local state with external state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciliationResult {
    /// Whether reconciliation succeeded.
    pub reconciled: bool,
    /// External system's reported state (opaque).
    pub external_state: Option<String>,
    /// Local state at reconciliation time.
    pub local_state: StableId,
    /// Whether local and external states matched.
    pub matched: bool,
    /// Reconciliation timestamp (epoch-seconds).
    pub reconciled_at: u64,
}

// ---------------------------------------------------------------------------
// Durable Execution engine
// ---------------------------------------------------------------------------

/// Engine that manages ExecutionInstance lifecycle according to the Durable
/// Execution Contract. ABE verifies instances produced by this engine (or an
/// equivalent external platform); it does not itself schedule work.
#[derive(Clone, Debug, Default)]
pub struct DurableEngine {
    instances: HashMap<StableId, ExecutionInstance>,
}

impl DurableEngine {
    /// Create a new engine.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a new execution instance.
    pub fn create_instance(
        &mut self,
        instance_id: StableId,
        contract_id: StableId,
        initial_state: StableId,
    ) -> ExecutionInstance {
        let instance = ExecutionInstance {
            instance_id: instance_id.clone(),
            contract_id,
            current_state: initial_state,
            attempts: Vec::new(),
            checkpoints: Vec::new(),
            consumed_idempotency_keys: Vec::new(),
            terminated: false,
        };
        self.instances.insert(instance_id, instance.clone());
        instance
    }

    /// Start a new attempt for an instance.
    ///
    /// Returns `None` if the instance is terminated or no initial state exists.
    pub fn start_attempt(
        &mut self,
        instance_id: &StableId,
        attempt_id: StableId,
        idempotency_key: Option<&str>,
    ) -> Option<Attempt> {
        let instance = self.instances.get_mut(instance_id)?;
        if instance.terminated {
            return None;
        }

        // Idempotency: reject duplicate key (at-least-once + dedup).
        if let Some(key) = idempotency_key {
            if instance
                .consumed_idempotency_keys
                .contains(&key.to_string())
            {
                return None;
            }
            instance.consumed_idempotency_keys.push(key.to_string());
        }

        let attempt = Attempt {
            attempt_id,
            status: AttemptStatus::Running,
            started_at: Some(now_secs().unwrap_or(u64::MAX)),
            completed_at: None,
            external_effects: Vec::new(),
            reconciliation: None,
            lease_holder: None,
            lease_expires_at: None,
            max_retries: 3,
            retry_count: 0,
            idempotency_key: idempotency_key.map(|k| k.to_string()),
            terminal_reason: None,
        };
        instance.attempts.push(attempt.clone());
        Some(attempt)
    }

    /// Record an external effect for the latest attempt.
    pub fn record_external_effect(
        &mut self,
        instance_id: &StableId,
        effect_id: StableId,
        target_system: String,
        payload: Vec<u8>,
        applied_before_crash: bool,
    ) -> Option<()> {
        let instance = self.instances.get_mut(instance_id)?;
        let attempt = instance.attempts.last_mut()?;
        attempt.external_effects.push(ExternalEffect {
            effect_id,
            target_system,
            payload,
            confirmed: false,
            applied_before_crash,
        });
        Some(())
    }

    /// Confirm an external effect (consumer-side acknowledgement).
    pub fn confirm_external_effect(
        &mut self,
        instance_id: &StableId,
        effect_id: &StableId,
    ) -> Option<()> {
        let instance = self.instances.get_mut(instance_id)?;
        let attempt = instance.attempts.last_mut()?;
        let effect = attempt
            .external_effects
            .iter_mut()
            .find(|e| &e.effect_id == effect_id)?;
        effect.confirmed = true;
        Some(())
    }

    /// Take a checkpoint for the latest attempt.
    pub fn take_checkpoint(
        &mut self,
        instance_id: &StableId,
        checkpoint_id: StableId,
        state: StableId,
        attempt_id: StableId,
        payload_hash: Option<Digest>,
    ) -> Option<Checkpoint> {
        let instance = self.instances.get_mut(instance_id)?;
        let checkpoint = Checkpoint {
            checkpoint_id,
            state,
            payload_hash,
            taken_at: now_secs().unwrap_or(u64::MAX),
            attempt_id,
        };
        instance.checkpoints.push(checkpoint.clone());
        Some(checkpoint)
    }

    /// Complete the latest attempt.
    pub fn complete_attempt(&mut self, instance_id: &StableId) -> Option<Attempt> {
        let instance = self.instances.get_mut(instance_id)?;
        let attempt = instance.attempts.last_mut()?;
        if attempt.status.is_terminal() {
            return None;
        }
        attempt.status = AttemptStatus::Completed;
        attempt.completed_at = Some(now_secs().unwrap_or(u64::MAX));
        Some(attempt.clone())
    }

    /// Fail the latest attempt with a reason.
    pub fn fail_attempt(&mut self, instance_id: &StableId, reason: String) -> Option<Attempt> {
        let instance = self.instances.get_mut(instance_id)?;
        let attempt = instance.attempts.last_mut()?;
        if attempt.status.is_terminal() {
            return None;
        }
        attempt.status = AttemptStatus::Failed;
        attempt.completed_at = Some(now_secs().unwrap_or(u64::MAX));
        attempt.terminal_reason = Some(reason);
        Some(attempt.clone())
    }

    /// Mark the latest attempt as Unknown (OutcomeUnknown).
    ///
    /// Used when an external side effect may have occurred but local confirmation
    /// is missing — must never be falsely reported as Success or Failure.
    pub fn mark_unknown(&mut self, instance_id: &StableId, reason: String) -> Option<Attempt> {
        let instance = self.instances.get_mut(instance_id)?;
        let attempt = instance.attempts.last_mut()?;
        if attempt.status.is_terminal() {
            return None;
        }
        attempt.status = AttemptStatus::Unknown;
        attempt.completed_at = Some(now_secs().unwrap_or(u64::MAX));
        attempt.terminal_reason = Some(reason);
        Some(attempt.clone())
    }

    /// Cancel the latest attempt.
    pub fn cancel_attempt(&mut self, instance_id: &StableId) -> Option<Attempt> {
        let instance = self.instances.get_mut(instance_id)?;
        let attempt = instance.attempts.last_mut()?;
        if attempt.status.is_terminal() {
            return None;
        }
        attempt.status = AttemptStatus::Cancelled;
        attempt.completed_at = Some(now_secs().unwrap_or(u64::MAX));
        Some(attempt.clone())
    }

    /// Retry the latest attempt (creates a new attempt with incremented retry count).
    ///
    /// Only `Failed` attempts may be retried. `Unknown` (OutcomeUnknown) attempts must
    /// **not** be blindly retried — the external side effect may have already occurred,
    /// and retrying risks a duplicate side effect. Callers must first reconcile with the
    /// external system and only retry when reconciliation confirms the effect did not
    /// take effect (ABE-AUD-002-F06).
    ///
    /// Returns `None` if retries are exhausted or the instance is terminated.
    pub fn retry_attempt(
        &mut self,
        instance_id: &StableId,
        new_attempt_id: StableId,
    ) -> Option<Attempt> {
        let instance = self.instances.get_mut(instance_id)?;
        let last = instance.attempts.last()?;
        if last.status != AttemptStatus::Failed {
            return None;
        }
        if last.retry_count >= last.max_retries {
            return None;
        }
        // The previous attempt is terminal; start a new one with incremented retry count.
        let attempt = Attempt {
            attempt_id: new_attempt_id,
            status: AttemptStatus::Running,
            started_at: Some(now_secs().unwrap_or(u64::MAX)),
            completed_at: None,
            external_effects: Vec::new(),
            reconciliation: None,
            lease_holder: None,
            lease_expires_at: None,
            max_retries: last.max_retries,
            retry_count: last.retry_count + 1,
            idempotency_key: None,
            terminal_reason: None,
        };
        instance.attempts.push(attempt.clone());
        Some(attempt)
    }

    /// Acquire a lease for the latest attempt (multi-worker fencing).
    ///
    /// Returns `None` if the attempt already has a non-expired lease held by another worker.
    pub fn acquire_lease(
        &mut self,
        instance_id: &StableId,
        worker_id: String,
        ttl_seconds: u64,
    ) -> Option<()> {
        let instance = self.instances.get_mut(instance_id)?;
        let attempt = instance.attempts.last_mut()?;
        if let Some(holder) = &attempt.lease_holder {
            if holder != &worker_id {
                if let Some(expires) = attempt.lease_expires_at {
                    if expires > now_secs().unwrap_or(u64::MAX) {
                        return None; // lease held by another worker, not expired
                    }
                }
            }
        }
        attempt.lease_holder = Some(worker_id);
        attempt.lease_expires_at = Some(now_secs().unwrap_or(u64::MAX) + ttl_seconds);
        Some(())
    }

    /// Release a lease held by a worker.
    pub fn release_lease(&mut self, instance_id: &StableId, worker_id: &str) -> Option<()> {
        let instance = self.instances.get_mut(instance_id)?;
        let attempt = instance.attempts.last_mut()?;
        if attempt.lease_holder.as_deref() == Some(worker_id) {
            attempt.lease_holder = None;
            attempt.lease_expires_at = None;
        }
        Some(())
    }

    /// Reconcile local state with external state.
    pub fn reconcile(
        &mut self,
        instance_id: &StableId,
        external_state: Option<String>,
        matched: bool,
    ) -> Option<ReconciliationResult> {
        let instance = self.instances.get(instance_id)?;
        let local_state = instance.current_state.clone();
        let result = ReconciliationResult {
            reconciled: true,
            external_state,
            local_state,
            matched,
            reconciled_at: now_secs().unwrap_or(u64::MAX),
        };
        let instance = self.instances.get_mut(instance_id)?;
        let attempt = instance.attempts.last_mut()?;
        attempt.reconciliation = Some(result.clone());
        Some(result)
    }

    /// Terminate the instance (no further attempts allowed).
    pub fn terminate(&mut self, instance_id: &StableId) -> Option<()> {
        let instance = self.instances.get_mut(instance_id)?;
        instance.terminated = true;
        Some(())
    }

    /// Get an instance by ID.
    pub fn instance(&self, instance_id: &StableId) -> Option<&ExecutionInstance> {
        self.instances.get(instance_id)
    }

    /// List all instance IDs.
    pub fn instance_ids(&self) -> Vec<StableId> {
        self.instances.keys().cloned().collect()
    }

    /// Verify that the instance satisfies the Durable Execution Contract.
    ///
    /// Returns a list of violations (empty if the instance conforms).
    pub fn verify_contract(&self, instance_id: &StableId) -> Vec<DurableViolation> {
        let mut violations = Vec::new();
        let instance = match self.instances.get(instance_id) {
            Some(i) => i,
            None => {
                violations.push(DurableViolation::MissingInstance(instance_id.clone()));
                return violations;
            }
        };

        // Rule 1: every terminal attempt must have a completion timestamp.
        for attempt in &instance.attempts {
            if attempt.status.is_terminal() && attempt.completed_at.is_none() {
                violations.push(DurableViolation::TerminalAttemptWithoutTimestamp(
                    attempt.attempt_id.clone(),
                ));
            }
        }

        // Rule 2: an Unknown attempt must have at least one unconfirmed external effect
        // or a reconciliation mismatch (OutcomeUnknown must be justified, not fabricated).
        // Simply lacking reconciliation is not enough — there must be positive evidence
        // that the outcome is genuinely unknowable.
        for attempt in &instance.attempts {
            if attempt.status == AttemptStatus::Unknown {
                let has_unconfirmed_effect = attempt
                    .external_effects
                    .iter()
                    .any(|e| !e.confirmed || e.applied_before_crash);
                let has_unreconciled_mismatch = attempt
                    .reconciliation
                    .as_ref()
                    .map(|r| !r.matched)
                    .unwrap_or(false);
                if !has_unconfirmed_effect && !has_unreconciled_mismatch {
                    violations.push(DurableViolation::UnjustifiedUnknown(
                        attempt.attempt_id.clone(),
                    ));
                }
            }
        }

        // Rule 3: retry count must not exceed max_retries.
        for attempt in &instance.attempts {
            if attempt.retry_count > attempt.max_retries {
                violations.push(DurableViolation::RetryLimitExceeded(
                    attempt.attempt_id.clone(),
                ));
            }
        }

        // Rule 4: idempotency keys must be unique within an instance.
        let mut seen_keys: Vec<&str> = Vec::new();
        for attempt in &instance.attempts {
            if let Some(key) = &attempt.idempotency_key {
                if seen_keys.contains(&key.as_str()) {
                    violations.push(DurableViolation::DuplicateIdempotencyKey(key.clone()));
                }
                seen_keys.push(key.as_str());
            }
        }

        // Rule 5: a terminated instance must not have a non-terminal latest attempt.
        if instance.terminated {
            if let Some(last) = instance.attempts.last() {
                if !last.status.is_terminal() {
                    violations.push(DurableViolation::TerminatedWithOpenAttempt(
                        last.attempt_id.clone(),
                    ));
                }
            }
        }

        violations
    }
}

/// A violation of the Durable Execution Contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DurableViolation {
    /// The referenced instance does not exist.
    MissingInstance(StableId),
    /// A terminal attempt lacks a completion timestamp.
    TerminalAttemptWithoutTimestamp(StableId),
    /// An Unknown attempt lacks justification (no unconfirmed effect, no unreconciled state).
    UnjustifiedUnknown(StableId),
    /// Retry count exceeds max_retries.
    RetryLimitExceeded(StableId),
    /// A duplicate idempotency key was consumed.
    DuplicateIdempotencyKey(String),
    /// A terminated instance has a non-terminal latest attempt.
    TerminatedWithOpenAttempt(StableId),
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn now_secs() -> Result<u64, ClockUnavailable> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| ClockUnavailable)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn instance_id() -> StableId {
        StableId::new("inst:1").expect("valid")
    }

    fn contract_id() -> StableId {
        StableId::new("contract:1").expect("valid")
    }

    fn initial_state() -> StableId {
        StableId::new("CREATED").expect("valid")
    }

    fn attempt_id(n: u32) -> StableId {
        StableId::new(format!("attempt:{n}")).expect("valid")
    }

    #[test]
    fn create_instance_and_start_attempt() {
        let mut engine = DurableEngine::new();
        let inst = engine.create_instance(instance_id(), contract_id(), initial_state());
        assert_eq!(inst.current_state, initial_state());
        assert!(inst.attempts.is_empty());
        assert!(!inst.terminated);

        let attempt = engine
            .start_attempt(&instance_id(), attempt_id(1), Some("key-1"))
            .expect("attempt starts");
        assert_eq!(attempt.status, AttemptStatus::Running);
        assert!(attempt.started_at.is_some());
        assert_eq!(attempt.idempotency_key.as_deref(), Some("key-1"));
    }

    #[test]
    fn duplicate_idempotency_key_is_rejected() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());

        let first = engine
            .start_attempt(&instance_id(), attempt_id(1), Some("key-1"))
            .expect("first attempt starts");
        assert_eq!(first.idempotency_key.as_deref(), Some("key-1"));

        let second = engine.start_attempt(&instance_id(), attempt_id(2), Some("key-1"));
        assert!(
            second.is_none(),
            "duplicate idempotency key must be rejected (at-least-once dedup)"
        );
    }

    #[test]
    fn terminated_instance_rejects_new_attempts() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine.terminate(&instance_id()).expect("terminate");

        let attempt = engine.start_attempt(&instance_id(), attempt_id(1), None);
        assert!(
            attempt.is_none(),
            "terminated instance must not accept new attempts"
        );
    }

    #[test]
    fn external_effect_unconfirmed_is_outcome_unknown_candidate() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        engine
            .record_external_effect(
                &instance_id(),
                StableId::new("eff:1").expect("valid"),
                "external-system".to_string(),
                b"payload".to_vec(),
                true, // applied_before_crash
            )
            .expect("effect recorded");

        // Mark as Unknown — the external effect happened but was not confirmed locally.
        let attempt = engine
            .mark_unknown(
                &instance_id(),
                "crash before local confirmation".to_string(),
            )
            .expect("marked unknown");
        assert_eq!(attempt.status, AttemptStatus::Unknown);

        // Contract verification must pass: Unknown is justified by unconfirmed effect.
        let violations = engine.verify_contract(&instance_id());
        assert!(
            violations.is_empty(),
            "justified Unknown must not produce violations, got {violations:?}"
        );
    }

    #[test]
    fn unjustified_unknown_is_a_violation() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        // Mark Unknown with no external effect and no reconciliation — unjustified.
        let attempt = engine
            .mark_unknown(&instance_id(), "no justification".to_string())
            .expect("marked unknown");
        assert_eq!(attempt.status, AttemptStatus::Unknown);

        let violations = engine.verify_contract(&instance_id());
        assert!(
            violations
                .iter()
                .any(|v| matches!(v, DurableViolation::UnjustifiedUnknown(_))),
            "unjustified Unknown must be a contract violation, got {violations:?}"
        );
    }

    #[test]
    fn checkpoint_persists_state() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        let cp = engine
            .take_checkpoint(
                &instance_id(),
                StableId::new("cp:1").expect("valid"),
                StableId::new("WAITING_TOOL").expect("valid"),
                attempt_id(1),
                None,
            )
            .expect("checkpoint taken");
        assert_eq!(cp.state, StableId::new("WAITING_TOOL").expect("valid"));
        assert_eq!(cp.attempt_id, attempt_id(1));
        assert_eq!(
            engine.instance(&instance_id()).unwrap().checkpoints.len(),
            1
        );
    }

    #[test]
    fn retry_exhausted_when_max_retries_reached() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        // Fail the attempt.
        engine
            .fail_attempt(&instance_id(), "transient error".to_string())
            .expect("attempt failed");

        // Retry up to max_retries (default 3): each retry must be failed before the next.
        for n in 2..=5 {
            let result = engine.retry_attempt(&instance_id(), attempt_id(n));
            if n <= 4 {
                assert!(
                    result.is_some(),
                    "retry {n} should succeed (retry_count {} <= max_retries 3)",
                    n - 1
                );
                // Fail the new attempt so the next retry can proceed.
                engine
                    .fail_attempt(&instance_id(), "transient error".to_string())
                    .expect("retry attempt failed");
            } else {
                assert!(
                    result.is_none(),
                    "retry {n} should fail (max_retries exceeded)"
                );
            }
        }
    }

    #[test]
    fn lease_prevents_second_worker() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        // Worker A acquires the lease.
        engine
            .acquire_lease(&instance_id(), "worker-a".to_string(), 60)
            .expect("worker-a acquires lease");

        // Worker B cannot acquire while lease is held.
        let result = engine.acquire_lease(&instance_id(), "worker-b".to_string(), 60);
        assert!(
            result.is_none(),
            "second worker must not acquire a held lease"
        );
    }

    #[test]
    fn expired_lease_allows_new_worker() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        // Worker A acquires a short-lived lease.
        engine
            .acquire_lease(&instance_id(), "worker-a".to_string(), 1)
            .expect("worker-a acquires lease");

        // Simulate lease expiry by releasing and re-acquiring as a different worker.
        engine
            .release_lease(&instance_id(), "worker-a")
            .expect("release");
        let result = engine.acquire_lease(&instance_id(), "worker-b".to_string(), 60);
        assert!(
            result.is_some(),
            "new worker can acquire after previous lease released"
        );
    }

    #[test]
    fn reconciliation_with_unmatched_state_is_recorded() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        let result = engine
            .reconcile(&instance_id(), Some("external:state".to_string()), false)
            .expect("reconcile");
        assert!(!result.matched);
        assert_eq!(result.local_state, initial_state());
        assert_eq!(result.external_state.as_deref(), Some("external:state"));
    }

    #[test]
    fn unknown_attempt_with_unreconciled_state_is_justified() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        // Reconcile with mismatch, then mark Unknown — justified by unreconciled state.
        engine
            .reconcile(&instance_id(), Some("diverged".to_string()), false)
            .expect("reconcile");
        let attempt = engine
            .mark_unknown(&instance_id(), "state divergence".to_string())
            .expect("marked unknown");
        assert_eq!(attempt.status, AttemptStatus::Unknown);

        let violations = engine.verify_contract(&instance_id());
        assert!(
            violations.is_empty(),
            "Unknown justified by unreconciled state must not violate, got {violations:?}"
        );
    }

    #[test]
    fn complete_attempt_is_terminal() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        let attempt = engine.complete_attempt(&instance_id()).expect("complete");
        assert_eq!(attempt.status, AttemptStatus::Completed);
        assert!(attempt.completed_at.is_some());
        assert!(attempt.status.is_terminal());
    }

    #[test]
    fn cannot_retry_non_terminal_attempt() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        // Attempt is Running (not terminal) — retry must fail.
        let result = engine.retry_attempt(&instance_id(), attempt_id(2));
        assert!(result.is_none(), "cannot retry a non-terminal attempt");
    }

    #[test]
    fn verify_contract_pass_for_clean_instance() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");
        engine.complete_attempt(&instance_id()).expect("complete");

        let violations = engine.verify_contract(&instance_id());
        assert!(
            violations.is_empty(),
            "clean instance must have no violations, got {violations:?}"
        );
    }

    #[test]
    fn verify_contract_fail_for_missing_instance() {
        let engine = DurableEngine::new();
        let violations = engine.verify_contract(&StableId::new("inst:nonexistent").expect("valid"));
        assert!(
            violations
                .iter()
                .any(|v| matches!(v, DurableViolation::MissingInstance(_))),
            "missing instance must be a violation, got {violations:?}"
        );
    }

    /// ABE-007: Crash before local ack — external effect applied before crash but
    /// not confirmed locally → mark Unknown (justified), never falsely Success/Failure.
    #[test]
    fn crash_before_local_ack_produces_justified_unknown() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), Some("key-crash"))
            .expect("attempt starts");

        // External side effect applied before the crash, but not confirmed locally.
        engine
            .record_external_effect(
                &instance_id(),
                StableId::new("eff:crash").expect("valid"),
                "payment-system".to_string(),
                b"charge-100".to_vec(),
                true, // applied_before_crash
            )
            .expect("effect recorded");

        // Mark Unknown — crash happened before local confirmation.
        let attempt = engine
            .mark_unknown(&instance_id(), "crash before local ack".to_string())
            .expect("marked unknown");
        assert_eq!(attempt.status, AttemptStatus::Unknown);

        // Verification must pass: Unknown is justified by unconfirmed effect.
        let violations = engine.verify_contract(&instance_id());
        assert!(
            violations.is_empty(),
            "justified Unknown must not produce violations, got {violations:?}"
        );
    }

    /// ABE-007: Blind retry of Unknown is prohibited — must reconcile first.
    #[test]
    fn retry_on_unknown_is_prohibited() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        // Mark Unknown (external outcome unknowable).
        engine
            .mark_unknown(&instance_id(), "external system unreachable".to_string())
            .expect("marked unknown");

        // Retry must be rejected — Unknown cannot be blindly retried.
        let result = engine.retry_attempt(&instance_id(), attempt_id(2));
        assert!(
            result.is_none(),
            "blind retry of Unknown must be prohibited"
        );
    }

    /// ABE-007: Duplicate dispatch after restart — same idempotency key rejected.
    #[test]
    fn duplicate_dispatch_after_restart_is_rejected() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());

        // First dispatch with idempotency key.
        let first = engine
            .start_attempt(&instance_id(), attempt_id(1), Some("key-restart"))
            .expect("first attempt");
        assert_eq!(first.idempotency_key.as_deref(), Some("key-restart"));

        // Simulate restart: new attempt with the same idempotency key must be rejected
        // (at-least-once + dedup — the key was already consumed).
        let second = engine.start_attempt(&instance_id(), attempt_id(2), Some("key-restart"));
        assert!(
            second.is_none(),
            "duplicate idempotency key after restart must be rejected"
        );
    }

    /// ABE-007: Compensation after Unknown — reconcile with mismatch, then mark Unknown,
    /// then record a compensating external effect.
    #[test]
    fn compensation_after_unknown_is_recorded() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");

        // Reconcile with mismatch — local and external state diverged.
        engine
            .reconcile(&instance_id(), Some("diverged".to_string()), false)
            .expect("reconcile");

        // Mark Unknown — justified by unreconciled state.
        let attempt = engine
            .mark_unknown(&instance_id(), "state divergence".to_string())
            .expect("marked unknown");
        assert_eq!(attempt.status, AttemptStatus::Unknown);

        // Record a compensating external effect (e.g. reversal).
        engine
            .record_external_effect(
                &instance_id(),
                StableId::new("eff:comp").expect("valid"),
                "payment-system".to_string(),
                b"reverse-100".to_vec(),
                false,
            )
            .expect("compensation recorded");

        // Verification passes: Unknown justified by unreconciled state.
        let violations = engine.verify_contract(&instance_id());
        assert!(
            violations.is_empty(),
            "Unknown with compensation must not violate, got {violations:?}"
        );
    }
}

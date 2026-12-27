//! `abe-conformance::durable_execution` — Durable Execution Contract, the canonical
//! outcome state machine, and crash-consistent recovery semantics.
//!
//! ABE defines the Durable Execution Contract but does **not** replace the integrating
//! party's execution platform. ABE verifies that execution events, state transitions,
//! and evidence satisfy the contract; the external platform performs scheduling,
//! persistence, and actual execution.
//!
//! # One outcome state machine
//!
//! [`OutcomeState`] is the single canonical outcome state machine. Every attempt,
//! every recovery decision and every runtime dispatch outcome is expressed in it:
//!
//! - [`OutcomeState::NotStarted`] — nothing was dispatched (no side effect).
//! - [`OutcomeState::Rejected`] — refused before dispatch (no side effect).
//! - [`OutcomeState::FailedNoEffect`] — failed **before** any side effect (retryable).
//! - [`OutcomeState::FailedWithEffect`] — failed **after** a side effect may have
//!   happened (never blindly retryable).
//! - [`OutcomeState::Started`] — dispatched, outcome not yet known.
//! - [`OutcomeState::Succeeded`] — completed and confirmed.
//! - [`OutcomeState::Indeterminate`] — the UNKNOWN state: the side effect may have
//!   happened and local confirmation is missing.
//! - [`OutcomeState::LostResponse`] — the response was lost (a flavour of UNKNOWN).
//! - [`OutcomeState::ReconciliationRequired`] — recovery found an uncertain side
//!   effect and demands external reconciliation instead of a redispatch.
//! - [`OutcomeState::Cancelled`] — stopped before completion.
//!
//! The transition whitelist in [`LEGAL_TRANSITIONS`] is the single source of truth:
//! an illegal transition returns [`DurableError::IllegalTransition`] instead of
//! silently mutating the recorded state.
//!
//! [`AttemptStatus`] is a deprecated alias of [`OutcomeState`] and
//! `ExecutionOutcome` (in `crate::runtime`) is a detail-carrying view that
//! delegates to it through `state()`.
//!
//! # Durable ordering contract
//!
//! The single source of truth for crash windows (Issue #114 / ABE-REV-019):
//!
//! **persist intent and COMMIT → dispatch the side effect → persist result and COMMIT**
//!
//! The dispatch window is opened by a second durable write
//! (`mark_dispatch_started`) that clears `effect_confirmed`, so recovery can tell
//! "the side effect was never dispatched" (safe to retry) from "the side effect may
//! have been applied" (reconciliation required, never a blind redispatch).
//!
//! # Idempotency
//!
//! [`IdempotencyKey`] is derived deterministically from
//! `(instance_id, contract_id, tool_call_id)`, so the key is stable across a
//! process restart. A retry reuses the key of the original attempt and the key stays
//! registered in `consumed_idempotency_keys`, so a second dispatch with the same key
//! is rejected.

use crate::runtime::ExecutionOutcome;
use crate::timeline::ClockUnavailable;
use abe_core::{Digest, StableId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::ops::Deref;
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// Canonical outcome state machine
// ---------------------------------------------------------------------------

/// Canonical outcome state of a single execution attempt.
///
/// This is the one state machine of the Durable Execution Contract. The former
/// `AttemptStatus` enum conflated "failed without side effect" and "failed after a
/// side effect"; those are now two distinct states
/// ([`OutcomeState::FailedNoEffect`] and [`OutcomeState::FailedWithEffect`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OutcomeState {
    /// Nothing was dispatched; no side effect occurred.
    NotStarted,
    /// The request was refused before dispatch; no side effect occurred.
    Rejected,
    /// Failed before any observable side effect. Only this state may be retried.
    FailedNoEffect,
    /// Failed after a side effect may have been applied. Never blindly retryable.
    FailedWithEffect,
    /// Dispatched; the outcome is not known yet.
    Started,
    /// Completed and confirmed.
    Succeeded,
    /// The UNKNOWN state: the side effect may have happened, confirmation is missing.
    Indeterminate,
    /// The response was lost; the side effect may have happened.
    LostResponse,
    /// Recovery found an uncertain side effect and demands external reconciliation.
    ReconciliationRequired,
    /// Stopped before completion; no side effect occurred.
    Cancelled,
}

/// Legal outcome transitions.
///
/// This table is the single source of truth for the outcome state machine.
///
/// Note what is **absent**: there is no transition from
/// [`OutcomeState::Indeterminate`] or [`OutcomeState::LostResponse`] into
/// [`OutcomeState::FailedNoEffect`]. An uncertain external side effect is never
/// downgraded to "no effect" — it must first be reconciled.
const LEGAL_TRANSITIONS: &[(OutcomeState, OutcomeState)] = &[
    (OutcomeState::NotStarted, OutcomeState::Rejected),
    (OutcomeState::NotStarted, OutcomeState::FailedNoEffect),
    (OutcomeState::NotStarted, OutcomeState::Cancelled),
    (OutcomeState::NotStarted, OutcomeState::Started),
    (OutcomeState::Started, OutcomeState::Succeeded),
    (OutcomeState::Started, OutcomeState::FailedNoEffect),
    (OutcomeState::Started, OutcomeState::FailedWithEffect),
    (OutcomeState::Started, OutcomeState::Indeterminate),
    (OutcomeState::Started, OutcomeState::LostResponse),
    (OutcomeState::Started, OutcomeState::ReconciliationRequired),
    (OutcomeState::Started, OutcomeState::Cancelled),
    (
        OutcomeState::FailedWithEffect,
        OutcomeState::ReconciliationRequired,
    ),
    (
        OutcomeState::Indeterminate,
        OutcomeState::ReconciliationRequired,
    ),
    (
        OutcomeState::LostResponse,
        OutcomeState::ReconciliationRequired,
    ),
    (
        OutcomeState::ReconciliationRequired,
        OutcomeState::Succeeded,
    ),
    (
        OutcomeState::ReconciliationRequired,
        OutcomeState::FailedWithEffect,
    ),
    (
        OutcomeState::ReconciliationRequired,
        OutcomeState::Indeterminate,
    ),
];

impl OutcomeState {
    /// Stable machine-readable name (also used as the persisted representation).
    pub fn as_str(&self) -> &'static str {
        match self {
            OutcomeState::NotStarted => "NOT_STARTED",
            OutcomeState::Rejected => "REJECTED",
            OutcomeState::FailedNoEffect => "FAILED_NO_EFFECT",
            OutcomeState::FailedWithEffect => "FAILED_WITH_EFFECT",
            OutcomeState::Started => "STARTED",
            OutcomeState::Succeeded => "SUCCEEDED",
            OutcomeState::Indeterminate => "INDETERMINATE",
            OutcomeState::LostResponse => "LOST_RESPONSE",
            OutcomeState::ReconciliationRequired => "RECONCILIATION_REQUIRED",
            OutcomeState::Cancelled => "CANCELLED",
        }
    }

    /// Parse a persisted state name.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "NOT_STARTED" => Some(OutcomeState::NotStarted),
            "REJECTED" => Some(OutcomeState::Rejected),
            "FAILED_NO_EFFECT" => Some(OutcomeState::FailedNoEffect),
            "FAILED_WITH_EFFECT" => Some(OutcomeState::FailedWithEffect),
            "STARTED" => Some(OutcomeState::Started),
            "SUCCEEDED" => Some(OutcomeState::Succeeded),
            "INDETERMINATE" => Some(OutcomeState::Indeterminate),
            "LOST_RESPONSE" => Some(OutcomeState::LostResponse),
            "RECONCILIATION_REQUIRED" => Some(OutcomeState::ReconciliationRequired),
            "CANCELLED" => Some(OutcomeState::Cancelled),
            _ => None,
        }
    }

    /// Whether the attempt has reached a final state.
    ///
    /// A terminal attempt is never mutated again; a retry opens a **new** attempt.
    pub fn is_terminal(&self) -> bool {
        !matches!(self, OutcomeState::NotStarted | OutcomeState::Started)
    }

    /// Whether the outcome is uncertain (the external side effect may have happened).
    pub fn is_unknown(&self) -> bool {
        matches!(
            self,
            OutcomeState::Indeterminate
                | OutcomeState::LostResponse
                | OutcomeState::ReconciliationRequired
        )
    }

    /// Whether a side effect may have been applied in this state.
    pub fn may_have_side_effect(&self) -> bool {
        matches!(
            self,
            OutcomeState::Started
                | OutcomeState::Succeeded
                | OutcomeState::FailedWithEffect
                | OutcomeState::Indeterminate
                | OutcomeState::LostResponse
                | OutcomeState::ReconciliationRequired
        )
    }

    /// Whether this state may be retried.
    ///
    /// Only [`OutcomeState::FailedNoEffect`] is retryable: the dispatch provably
    /// had no side effect, so re-dispatching is safe.
    pub fn is_retryable(&self) -> bool {
        matches!(self, OutcomeState::FailedNoEffect)
    }

    /// All states reachable from this one.
    pub fn legal_transitions(&self) -> Vec<OutcomeState> {
        LEGAL_TRANSITIONS
            .iter()
            .filter(|(from, _)| from == self)
            .map(|(_, to)| *to)
            .collect()
    }

    /// Whether the transition is allowed by the transition table.
    pub fn can_transition_to(&self, next: OutcomeState) -> bool {
        LEGAL_TRANSITIONS
            .iter()
            .any(|(from, to)| *from == *self && *to == next)
    }

    /// Apply a transition, or fail without mutating anything.
    pub fn transition_to(&self, next: OutcomeState) -> Result<OutcomeState, DurableError> {
        if self.can_transition_to(next) {
            Ok(next)
        } else {
            Err(DurableError::IllegalTransition {
                from: *self,
                to: next,
            })
        }
    }
}

impl fmt::Display for OutcomeState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Deprecated alias of the canonical outcome state machine.
///
/// `AttemptStatus` used to carry a single `Failed` variant that conflated
/// "failed without side effect" with "failed after a side effect". It is kept as an
/// alias so downstream code keeps compiling; use [`OutcomeState`] instead.
///
/// The legacy variant names remain available as associated constants:
/// `Pending`, `Running`, `Completed`, `Failed`, `Cancelled` and `Unknown`.
///
/// Note: the legacy `Failed` name maps to [`OutcomeState::FailedNoEffect`] (the
/// semantics the legacy `fail_attempt` API had). A failure that may have produced a
/// side effect is [`OutcomeState::FailedWithEffect`] and is **not** equal to the
/// legacy `Failed` constant, so legacy "may I retry?" checks stay fail-safe.
pub type AttemptStatus = OutcomeState;

impl OutcomeState {
    /// Legacy name for [`OutcomeState::NotStarted`].
    #[allow(non_upper_case_globals)]
    pub const Pending: OutcomeState = OutcomeState::NotStarted;
    /// Legacy name for [`OutcomeState::Started`].
    #[allow(non_upper_case_globals)]
    pub const Running: OutcomeState = OutcomeState::Started;
    /// Legacy name for [`OutcomeState::Succeeded`].
    #[allow(non_upper_case_globals)]
    pub const Completed: OutcomeState = OutcomeState::Succeeded;
    /// Legacy name for [`OutcomeState::FailedNoEffect`].
    ///
    /// The legacy `Failed` state was ambiguous; it maps to the no-effect variant.
    /// Use [`OutcomeState::FailedWithEffect`] for a failure that may have applied a
    /// side effect.
    #[allow(non_upper_case_globals)]
    pub const Failed: OutcomeState = OutcomeState::FailedNoEffect;
    /// Legacy name for [`OutcomeState::Cancelled`].
    #[allow(non_upper_case_globals)]
    pub const Cancelled: OutcomeState = OutcomeState::Cancelled;
    /// Legacy name for [`OutcomeState::Indeterminate`].
    #[allow(non_upper_case_globals)]
    pub const Unknown: OutcomeState = OutcomeState::Indeterminate;
}

// ---------------------------------------------------------------------------
// Idempotency key
// ---------------------------------------------------------------------------

/// Stable idempotency key of one logical dispatch.
///
/// The key is derived deterministically from
/// `(instance_id, contract_id, tool_call_id)` and is therefore stable across a
/// process restart: after the instance is restored from durable storage the same
/// logical operation still carries the same key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IdempotencyKey(String);

impl IdempotencyKey {
    /// Prefix of every derived key.
    pub const PREFIX: &'static str = "ik-";

    /// Wrap an existing key value.
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }

    /// Derive the key of one logical dispatch.
    ///
    /// The derivation is a pure function of the three identifiers, so two processes
    /// (or two attempts of the same operation) compute the same key.
    pub fn derive(instance_id: &StableId, contract_id: &StableId, tool_call_id: &str) -> Self {
        let material = format!(
            "abe.durable.idempotency.v1\n{}\n{}\n{}",
            instance_id.as_str(),
            contract_id.as_str(),
            tool_call_id
        );
        Self(format!(
            "{}{}",
            Self::PREFIX,
            Digest::of_str(&material).as_str()
        ))
    }

    /// Raw key value.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consume the key and return the raw value.
    pub fn into_inner(self) -> String {
        self.0
    }
}

impl Deref for IdempotencyKey {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for IdempotencyKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Error of the Durable Execution engine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DurableError {
    /// The requested transition is not in the transition table.
    IllegalTransition {
        /// Current state.
        from: OutcomeState,
        /// Requested state.
        to: OutcomeState,
    },
    /// The idempotency key was already consumed by this instance.
    DuplicateIdempotencyKey(String),
    /// The attempt is not in a retryable state.
    NotRetryable {
        /// Current state of the attempt.
        state: OutcomeState,
    },
    /// The retry budget is exhausted.
    RetryLimitExceeded,
    /// The instance does not exist.
    UnknownInstance(String),
    /// The instance is terminated.
    InstanceTerminated,
    /// The durable journal failed.
    Storage(String),
}

impl fmt::Display for DurableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DurableError::IllegalTransition { from, to } => {
                write!(f, "illegal outcome transition {from} -> {to}")
            }
            DurableError::DuplicateIdempotencyKey(key) => {
                write!(f, "idempotency key `{key}` was already consumed")
            }
            DurableError::NotRetryable { state } => {
                write!(f, "an attempt in state {state} must not be retried")
            }
            DurableError::RetryLimitExceeded => write!(f, "the retry budget is exhausted"),
            DurableError::UnknownInstance(id) => write!(f, "unknown execution instance `{id}`"),
            DurableError::InstanceTerminated => {
                write!(f, "the execution instance is terminated")
            }
            DurableError::Storage(message) => write!(f, "durable journal failure: {message}"),
        }
    }
}

impl std::error::Error for DurableError {}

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
    pub consumed_idempotency_keys: Vec<IdempotencyKey>,
    /// Whether the instance is terminated (no further attempts allowed).
    pub terminated: bool,
}

/// A single attempt of an execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    /// Attempt identifier.
    pub attempt_id: StableId,
    /// Current outcome state.
    pub status: OutcomeState,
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
    pub idempotency_key: Option<IdempotencyKey>,
    /// Terminal reason (human-readable).
    pub terminal_reason: Option<String>,
    /// Tool call this attempt dispatches (used to re-derive the idempotency key).
    pub tool_call_id: Option<String>,
    /// Tri-state confirmation of the external side effect.
    ///
    /// `None` means *unknown* (the dispatch window was opened and the result was
    /// never persisted), `Some(false)` means *confirmed absent* (the side effect
    /// was never dispatched) and `Some(true)` means *confirmed applied*.
    pub effect_confirmed: Option<bool>,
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
// Durable journal (persistence boundary)
// ---------------------------------------------------------------------------

/// One durable attempt record as written by a journal.
///
/// This is the boundary type between the conformance engine (which owns the state
/// machine) and a durable store (which owns the bytes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedAttempt {
    /// Execution instance identifier.
    pub execution_id: String,
    /// Attempt identifier.
    pub attempt_id: String,
    /// Idempotency key of the logical dispatch.
    pub idempotency_key: String,
    /// Outcome state at the time of the write.
    pub state: OutcomeState,
    /// Contract the instance serves.
    pub contract_id: String,
    /// Serialized intent (written before the side effect is dispatched).
    pub intent_json: Option<String>,
    /// Serialized result (written after the side effect completed).
    pub result_json: Option<String>,
    /// Tri-state side-effect confirmation (see [`Attempt::effect_confirmed`]).
    pub effect_confirmed: Option<bool>,
    /// Epoch-seconds of the write.
    pub updated_at: u64,
    /// Number of retries already performed for this dispatch.
    pub retry_count: u32,
}

/// Durable journal of execution attempts.
///
/// The ordering contract is enforced by the caller of this trait:
///
/// 1. `persist_intent` (or `persist_retry_intent`) — the intent is durable;
/// 2. `mark_dispatch_started` — the dispatch window is open, the side effect may
///    have happened;
/// 3. the side effect is dispatched;
/// 4. `persist_result` — the result is durable.
pub trait AttemptJournal {
    /// Load every persisted attempt.
    fn load_all_attempts(&self) -> Result<Vec<PersistedAttempt>, DurableError>;

    /// Load the persisted attempts of one execution instance.
    fn load_attempts(&self, execution_id: &str) -> Result<Vec<PersistedAttempt>, DurableError>;

    /// Persist the intent of a **new** dispatch and commit.
    ///
    /// A key that was already consumed must be rejected with
    /// [`DurableError::DuplicateIdempotencyKey`].
    fn persist_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError>;

    /// Persist the intent of a **retry** of an already consumed key and commit.
    ///
    /// The retry reuses the idempotency key of the original dispatch, so the record
    /// is updated in place instead of creating a second dispatch.
    fn persist_retry_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError>;

    /// Open the dispatch window: the side effect may now be applied.
    fn mark_dispatch_started(
        &self,
        execution_id: &str,
        attempt_id: &str,
    ) -> Result<(), DurableError>;

    /// Persist the result of a dispatch and commit.
    fn persist_result(
        &self,
        execution_id: &str,
        attempt_id: &str,
        state: OutcomeState,
        effect_confirmed: Option<bool>,
        result_json: Option<&str>,
    ) -> Result<(), DurableError>;
}

// ---------------------------------------------------------------------------
// Recovery
// ---------------------------------------------------------------------------

/// What recovery decided about one attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RecoveryAction {
    /// Nothing to do: the attempt was already terminal and known.
    None,
    /// The side effect was never dispatched: a retry with the same idempotency key
    /// is safe.
    RetrySafe,
    /// The side effect may have been applied: external reconciliation is required
    /// and the dispatch must not be repeated.
    ReconciliationRequired,
    /// The outcome was unknown and was preserved as-is (never downgraded).
    UnknownPreserved,
    /// The recorded state could not be legally transitioned: manual review is
    /// required.
    ManualReview,
}

/// Recovery decision for one attempt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptRecovery {
    /// Attempt identifier.
    pub attempt_id: StableId,
    /// Idempotency key of the attempt.
    pub idempotency_key: IdempotencyKey,
    /// State before recovery.
    pub before: OutcomeState,
    /// State after recovery.
    pub after: OutcomeState,
    /// What recovery decided.
    pub action: RecoveryAction,
    /// Human-readable justification.
    pub reason: String,
}

/// Recovery decision for one execution instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceRecovery {
    /// Instance identifier.
    pub execution_id: StableId,
    /// Contract the instance serves.
    pub contract_id: StableId,
    /// Per-attempt decisions.
    pub attempts: Vec<AttemptRecovery>,
}

/// Result of a recovery run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryReport {
    /// Per-instance recovery decisions.
    pub instances: Vec<InstanceRecovery>,
}

impl RecoveryReport {
    /// Whether any attempt requires external reconciliation.
    pub fn requires_reconciliation(&self) -> bool {
        self.instances.iter().any(|i| {
            i.attempts
                .iter()
                .any(|a| a.action == RecoveryAction::ReconciliationRequired)
        })
    }

    /// Whether any attempt may be retried safely.
    pub fn has_retry_safe_attempt(&self) -> bool {
        self.instances.iter().any(|i| {
            i.attempts
                .iter()
                .any(|a| a.action == RecoveryAction::RetrySafe)
        })
    }
}

/// Result of one durable dispatch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DurableDispatch {
    /// Attempt identifier.
    pub attempt_id: StableId,
    /// Idempotency key of the dispatch.
    pub idempotency_key: IdempotencyKey,
    /// Outcome state after the dispatch.
    pub state: OutcomeState,
    /// Tri-state side-effect confirmation.
    pub effect_confirmed: Option<bool>,
}
// ---------------------------------------------------------------------------
// Durable Execution engine
// ---------------------------------------------------------------------------

/// Engine that manages ExecutionInstance lifecycle according to the Durable
/// Execution Contract.
///
/// The engine owns the outcome state machine and the idempotency bookkeeping;
/// durability itself is delegated to an [`AttemptJournal`].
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

    /// Register a restored instance (for example after a process restart).
    pub fn restore_instance(&mut self, instance: ExecutionInstance) -> ExecutionInstance {
        self.instances
            .insert(instance.instance_id.clone(), instance.clone());
        instance
    }

    /// Start a new attempt for an instance.
    ///
    /// Returns `None` if the instance is terminated, unknown, or if the
    /// idempotency key was already consumed.
    pub fn start_attempt(
        &mut self,
        instance_id: &StableId,
        attempt_id: StableId,
        idempotency_key: Option<&str>,
    ) -> Option<Attempt> {
        let key = idempotency_key.map(IdempotencyKey::new);
        self.start_attempt_internal(instance_id, attempt_id, key, None)
            .ok()
    }

    /// Start a new attempt with an explicit idempotency key.
    ///
    /// Fails with [`DurableError::DuplicateIdempotencyKey`] when the key was
    /// already consumed by this instance (at-least-once dispatch deduplication).
    pub fn start_attempt_with_key(
        &mut self,
        instance_id: &StableId,
        attempt_id: StableId,
        idempotency_key: IdempotencyKey,
    ) -> Result<Attempt, DurableError> {
        self.start_attempt_internal(instance_id, attempt_id, Some(idempotency_key), None)
    }

    /// Start a new attempt whose idempotency key is derived from
    /// `(instance_id, contract_id, tool_call_id)`.
    pub fn start_derived_attempt(
        &mut self,
        instance_id: &StableId,
        attempt_id: StableId,
        tool_call_id: &str,
    ) -> Result<Attempt, DurableError> {
        let key = self.derived_key(instance_id, tool_call_id)?;
        self.start_attempt_internal(
            instance_id,
            attempt_id,
            Some(key),
            Some(tool_call_id.to_string()),
        )
    }

    fn derived_key(
        &self,
        instance_id: &StableId,
        tool_call_id: &str,
    ) -> Result<IdempotencyKey, DurableError> {
        let instance = self
            .instances
            .get(instance_id)
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        Ok(IdempotencyKey::derive(
            instance_id,
            &instance.contract_id,
            tool_call_id,
        ))
    }

    fn start_attempt_internal(
        &mut self,
        instance_id: &StableId,
        attempt_id: StableId,
        idempotency_key: Option<IdempotencyKey>,
        tool_call_id: Option<String>,
    ) -> Result<Attempt, DurableError> {
        let instance = self
            .instances
            .get_mut(instance_id)
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        if instance.terminated {
            return Err(DurableError::InstanceTerminated);
        }
        if let Some(key) = &idempotency_key {
            if instance.consumed_idempotency_keys.contains(key) {
                return Err(DurableError::DuplicateIdempotencyKey(
                    key.as_str().to_string(),
                ));
            }
            instance.consumed_idempotency_keys.push(key.clone());
        }

        let attempt = Attempt {
            attempt_id,
            status: OutcomeState::Started,
            started_at: Some(now_secs().unwrap_or(u64::MAX)),
            completed_at: None,
            external_effects: Vec::new(),
            reconciliation: None,
            lease_holder: None,
            lease_expires_at: None,
            max_retries: 3,
            retry_count: 0,
            idempotency_key,
            terminal_reason: None,
            tool_call_id,
            // The dispatch window is not open yet: the side effect provably has
            // not been applied.
            effect_confirmed: Some(false),
        };
        instance.attempts.push(attempt.clone());
        Ok(attempt)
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

    /// Apply an outcome transition to the latest attempt.
    ///
    /// The transition table decides: an illegal transition returns
    /// [`DurableError::IllegalTransition`] and the recorded state is unchanged.
    pub fn transition_attempt(
        &mut self,
        instance_id: &StableId,
        to: OutcomeState,
    ) -> Result<Attempt, DurableError> {
        let instance = self
            .instances
            .get_mut(instance_id)
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        let attempt = instance
            .attempts
            .last_mut()
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        let next = attempt.status.transition_to(to)?;
        attempt.status = next;
        if next.is_terminal() && attempt.completed_at.is_none() {
            attempt.completed_at = Some(now_secs().unwrap_or(u64::MAX));
        }
        Ok(attempt.clone())
    }

    /// Complete the latest attempt.
    pub fn complete_attempt(&mut self, instance_id: &StableId) -> Option<Attempt> {
        self.transition_attempt(instance_id, OutcomeState::Succeeded)
            .ok()
    }

    /// Fail the latest attempt, asserting that no side effect was applied.
    ///
    /// Deprecated in favour of the explicit
    /// [`DurableEngine::fail_attempt_without_effect`] /
    /// [`DurableEngine::fail_attempt_with_effect`] pair.
    pub fn fail_attempt(&mut self, instance_id: &StableId, reason: String) -> Option<Attempt> {
        self.fail_attempt_without_effect(instance_id, reason).ok()
    }

    /// Fail the latest attempt: the dispatch provably had no side effect.
    pub fn fail_attempt_without_effect(
        &mut self,
        instance_id: &StableId,
        reason: String,
    ) -> Result<Attempt, DurableError> {
        let attempt = self.transition_attempt(instance_id, OutcomeState::FailedNoEffect)?;
        self.set_terminal_reason(instance_id, &attempt.attempt_id, Some(reason));
        self.set_effect_confirmed(instance_id, &attempt.attempt_id, Some(false))?;
        self.latest_attempt(instance_id)
            .ok_or(DurableError::UnknownInstance(
                instance_id.as_str().to_string(),
            ))
    }

    /// Fail the latest attempt: a side effect may already have been applied.
    ///
    /// The attempt is **not** retryable: it must be reconciled first.
    pub fn fail_attempt_with_effect(
        &mut self,
        instance_id: &StableId,
        reason: String,
    ) -> Result<Attempt, DurableError> {
        let attempt = self.transition_attempt(instance_id, OutcomeState::FailedWithEffect)?;
        self.set_terminal_reason(instance_id, &attempt.attempt_id, Some(reason));
        self.set_effect_confirmed(instance_id, &attempt.attempt_id, Some(true))?;
        self.latest_attempt(instance_id)
            .ok_or(DurableError::UnknownInstance(
                instance_id.as_str().to_string(),
            ))
    }

    /// Mark the latest attempt as Unknown (OutcomeUnknown).
    ///
    /// Used when an external side effect may have occurred but local confirmation
    /// is missing — must never be falsely reported as Success or Failure.
    pub fn mark_unknown(&mut self, instance_id: &StableId, reason: String) -> Option<Attempt> {
        let attempt = self
            .transition_attempt(instance_id, OutcomeState::Indeterminate)
            .ok()?;
        self.set_terminal_reason(instance_id, &attempt.attempt_id, Some(reason));
        self.set_effect_confirmed(instance_id, &attempt.attempt_id, None)
            .ok()?;
        self.latest_attempt(instance_id)
    }

    /// Mark the latest attempt as "the response was lost" (a flavour of Unknown).
    pub fn mark_lost_response(
        &mut self,
        instance_id: &StableId,
        reason: String,
    ) -> Option<Attempt> {
        let attempt = self
            .transition_attempt(instance_id, OutcomeState::LostResponse)
            .ok()?;
        self.set_terminal_reason(instance_id, &attempt.attempt_id, Some(reason));
        self.set_effect_confirmed(instance_id, &attempt.attempt_id, None)
            .ok()?;
        self.latest_attempt(instance_id)
    }

    /// Mark the latest attempt as requiring external reconciliation.
    pub fn mark_reconciliation_required(
        &mut self,
        instance_id: &StableId,
        reason: String,
    ) -> Option<Attempt> {
        let attempt = self
            .transition_attempt(instance_id, OutcomeState::ReconciliationRequired)
            .ok()?;
        self.set_terminal_reason(instance_id, &attempt.attempt_id, Some(reason));
        self.set_effect_confirmed(instance_id, &attempt.attempt_id, None)
            .ok()?;
        self.latest_attempt(instance_id)
    }

    /// Reject the latest attempt (nothing was dispatched).
    pub fn reject_attempt(&mut self, instance_id: &StableId, reason: String) -> Option<Attempt> {
        let attempt = self
            .transition_attempt(instance_id, OutcomeState::Rejected)
            .ok()?;
        self.set_terminal_reason(instance_id, &attempt.attempt_id, Some(reason));
        self.set_effect_confirmed(instance_id, &attempt.attempt_id, Some(false))
            .ok()?;
        self.latest_attempt(instance_id)
    }

    /// Cancel the latest attempt.
    pub fn cancel_attempt(&mut self, instance_id: &StableId) -> Option<Attempt> {
        let attempt = self
            .transition_attempt(instance_id, OutcomeState::Cancelled)
            .ok()?;
        self.set_effect_confirmed(instance_id, &attempt.attempt_id, Some(false))
            .ok()?;
        self.latest_attempt(instance_id)
    }

    /// Retry the latest attempt (creates a new attempt with incremented retry count).
    ///
    /// Only [`OutcomeState::FailedNoEffect`] may be retried: the dispatch provably
    /// had no side effect. An unknown outcome (`Indeterminate`, `LostResponse`,
    /// `ReconciliationRequired`) must **not** be blindly retried — the external
    /// side effect may already have occurred.
    ///
    /// The retry **reuses the idempotency key** of the original attempt, so the
    /// external system can deduplicate it.
    ///
    /// Returns `None` if the attempt is not retryable, if the retry budget is
    /// exhausted, or if the instance is terminated.
    pub fn retry_attempt(
        &mut self,
        instance_id: &StableId,
        new_attempt_id: StableId,
    ) -> Option<Attempt> {
        self.retry_attempt_checked(instance_id, new_attempt_id).ok()
    }

    /// Retry the latest attempt, reporting why a retry is refused.
    pub fn retry_attempt_checked(
        &mut self,
        instance_id: &StableId,
        new_attempt_id: StableId,
    ) -> Result<Attempt, DurableError> {
        let instance = self
            .instances
            .get_mut(instance_id)
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        if instance.terminated {
            return Err(DurableError::InstanceTerminated);
        }
        let last = instance
            .attempts
            .last()
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        if !last.status.is_retryable() {
            return Err(DurableError::NotRetryable { state: last.status });
        }
        if last.retry_count >= last.max_retries {
            return Err(DurableError::RetryLimitExceeded);
        }
        // The retry reuses the idempotency key of the original dispatch: the key
        // stays registered in `consumed_idempotency_keys`, so a *second* dispatch
        // with the same key is still rejected.
        let key = last.idempotency_key.clone();
        let tool_call_id = last.tool_call_id.clone();
        let attempt = Attempt {
            attempt_id: new_attempt_id,
            status: OutcomeState::Started,
            started_at: Some(now_secs().unwrap_or(u64::MAX)),
            completed_at: None,
            external_effects: Vec::new(),
            reconciliation: None,
            lease_holder: None,
            lease_expires_at: None,
            max_retries: last.max_retries,
            retry_count: last.retry_count + 1,
            idempotency_key: key,
            terminal_reason: None,
            tool_call_id,
            effect_confirmed: Some(false),
        };
        instance.attempts.push(attempt.clone());
        Ok(attempt)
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

    fn latest_attempt(&self, instance_id: &StableId) -> Option<Attempt> {
        self.instances
            .get(instance_id)
            .and_then(|i| i.attempts.last())
            .cloned()
    }

    fn set_terminal_reason(
        &mut self,
        instance_id: &StableId,
        attempt_id: &StableId,
        reason: Option<String>,
    ) {
        if let Some(instance) = self.instances.get_mut(instance_id) {
            if let Some(attempt) = instance
                .attempts
                .iter_mut()
                .find(|a| &a.attempt_id == attempt_id)
            {
                attempt.terminal_reason = reason;
            }
        }
    }

    fn set_effect_confirmed(
        &mut self,
        instance_id: &StableId,
        attempt_id: &StableId,
        confirmed: Option<bool>,
    ) -> Result<(), DurableError> {
        let instance = self
            .instances
            .get_mut(instance_id)
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        let attempt = instance
            .attempts
            .iter_mut()
            .find(|a| &a.attempt_id == attempt_id)
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        attempt.effect_confirmed = confirmed;
        Ok(())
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

        // Rule 2: an unknown outcome must be justified by evidence, not fabricated.
        // Positive evidence is an unconfirmed external effect or an unreconciled
        // state divergence; a `ReconciliationRequired` attempt is justified by the
        // unknown side-effect confirmation itself.
        for attempt in &instance.attempts {
            if attempt.status.is_unknown() {
                let has_unconfirmed_effect = attempt
                    .external_effects
                    .iter()
                    .any(|e| !e.confirmed || e.applied_before_crash);
                let has_unreconciled_mismatch = attempt
                    .reconciliation
                    .as_ref()
                    .map(|r| !r.matched)
                    .unwrap_or(false);
                let unresolved_effect = attempt.status == OutcomeState::ReconciliationRequired
                    && attempt.effect_confirmed.is_none();
                if !has_unconfirmed_effect && !has_unreconciled_mismatch && !unresolved_effect {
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

        // Rule 4: an idempotency key may only be reused by the direct retry of the
        // same dispatch (the retry count must advance by one).
        let mut seen: Vec<(String, u32)> = Vec::new();
        for attempt in &instance.attempts {
            if let Some(key) = &attempt.idempotency_key {
                let key_str = key.as_str().to_string();
                match seen.iter_mut().find(|(k, _)| *k == key_str) {
                    Some((_, last_retry)) => {
                        if attempt.retry_count != *last_retry + 1 {
                            violations
                                .push(DurableViolation::DuplicateIdempotencyKey(key_str.clone()));
                        }
                        *last_retry = attempt.retry_count;
                    }
                    None => seen.push((key_str, attempt.retry_count)),
                }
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

        // Rule 6: an unknown outcome must not be followed by another attempt
        // without a reconciliation (P4: no automatic retry of an unknown outcome).
        for (index, attempt) in instance.attempts.iter().enumerate() {
            if attempt.status.is_unknown()
                && index + 1 < instance.attempts.len()
                && attempt.reconciliation.is_none()
            {
                violations.push(DurableViolation::UnknownOutcomeRetried(
                    attempt.attempt_id.clone(),
                ));
            }
        }

        violations
    }

    /// Dispatch one attempt durably, following the ordering contract.
    ///
    /// 1. persist the intent and commit;
    /// 2. open the dispatch window (the side effect may now be applied);
    /// 3. dispatch the side effect;
    /// 4. persist the result and commit.
    ///
    /// A failure of any durable write aborts the dispatch and leaves the recorded
    /// state at the last durable fact, which is exactly what recovery expects.
    pub fn dispatch_durably(
        &mut self,
        journal: &dyn AttemptJournal,
        instance_id: &StableId,
        attempt_id: StableId,
        tool_call_id: &str,
        effect: &mut dyn FnMut() -> ExecutionOutcome,
    ) -> Result<DurableDispatch, DurableError> {
        let contract_id = {
            let instance = self
                .instances
                .get(instance_id)
                .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
            instance.contract_id.clone()
        };
        let key = IdempotencyKey::derive(instance_id, &contract_id, tool_call_id);

        // A retry of the same logical operation: the previous attempt failed
        // without side effect and carries the same derived key.
        let is_retry = self
            .instances
            .get(instance_id)
            .and_then(|i| i.attempts.last())
            .map(|a| a.status.is_retryable() && a.idempotency_key.as_ref() == Some(&key))
            .unwrap_or(false);

        let attempt = if is_retry {
            self.retry_attempt_checked(instance_id, attempt_id.clone())?
        } else {
            self.start_attempt_with_key(instance_id, attempt_id.clone(), key.clone())?
        };

        let intent_json = serde_json::to_string(&serde_json::json!({
            "tool_call_id": tool_call_id,
            "idempotency_key": key.as_str(),
            "contract_id": contract_id.as_str(),
        }))
        .ok();
        let persisted = PersistedAttempt {
            execution_id: instance_id.as_str().to_string(),
            attempt_id: attempt.attempt_id.as_str().to_string(),
            idempotency_key: key.as_str().to_string(),
            state: OutcomeState::Started,
            contract_id: contract_id.as_str().to_string(),
            intent_json,
            result_json: None,
            effect_confirmed: Some(false),
            updated_at: now_secs().unwrap_or(u64::MAX),
            retry_count: attempt.retry_count,
        };

        // 1. persist the intent and commit.
        if is_retry {
            journal.persist_retry_intent(&persisted)?;
        } else {
            journal.persist_intent(&persisted)?;
        }
        self.set_effect_confirmed(instance_id, &attempt_id, Some(false))?;

        // 2. open the dispatch window: from here on the side effect may be applied.
        journal.mark_dispatch_started(&persisted.execution_id, &persisted.attempt_id)?;
        self.set_effect_confirmed(instance_id, &attempt_id, None)?;

        // 3. dispatch the side effect.
        let outcome = effect();

        // 4. persist the result and commit.
        let (state, confirmed) = outcome_to_durable_state(&outcome);
        let result_json = serde_json::to_string(&serde_json::json!({
            "state": state.as_str(),
            "outcome": serde_json::to_value(&outcome).ok(),
        }))
        .ok();
        journal.persist_result(
            &persisted.execution_id,
            &persisted.attempt_id,
            state,
            confirmed,
            result_json.as_deref(),
        )?;
        self.apply_outcome(instance_id, &attempt_id, state, confirmed)?;

        Ok(DurableDispatch {
            attempt_id,
            idempotency_key: key,
            state,
            effect_confirmed: confirmed,
        })
    }

    fn apply_outcome(
        &mut self,
        instance_id: &StableId,
        attempt_id: &StableId,
        state: OutcomeState,
        confirmed: Option<bool>,
    ) -> Result<(), DurableError> {
        let instance = self
            .instances
            .get_mut(instance_id)
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        let attempt = instance
            .attempts
            .iter_mut()
            .find(|a| &a.attempt_id == attempt_id)
            .ok_or_else(|| DurableError::UnknownInstance(instance_id.as_str().to_string()))?;
        let next = attempt.status.transition_to(state)?;
        attempt.status = next;
        attempt.effect_confirmed = confirmed;
        if next.is_terminal() && attempt.completed_at.is_none() {
            attempt.completed_at = Some(now_secs().unwrap_or(u64::MAX));
        }
        Ok(())
    }

    /// Recover every persisted attempt of the journal.
    ///
    /// Recovery never dispatches a side effect:
    ///
    /// - an attempt whose intent was persisted but whose dispatch never started
    ///   (`effect_confirmed = Some(false)`) becomes
    ///   [`OutcomeState::FailedNoEffect`] and may be retried with the **same**
    ///   idempotency key;
    /// - an attempt whose dispatch window was opened but whose result was never
    ///   persisted (`effect_confirmed = None`) becomes
    ///   [`OutcomeState::ReconciliationRequired`] and must be reconciled
    ///   externally;
    /// - an unknown outcome is preserved: it is never downgraded to
    ///   [`OutcomeState::FailedNoEffect`].
    pub fn recover(
        &mut self,
        journal: &dyn AttemptJournal,
    ) -> Result<RecoveryReport, DurableError> {
        let rows = journal.load_all_attempts()?;
        let mut order: Vec<String> = Vec::new();
        let mut groups: HashMap<String, Vec<PersistedAttempt>> = HashMap::new();
        for row in rows {
            if !groups.contains_key(&row.execution_id) {
                order.push(row.execution_id.clone());
            }
            groups
                .entry(row.execution_id.clone())
                .or_default()
                .push(row);
        }

        let mut report = RecoveryReport::default();
        for execution_id in order {
            let mut rows = groups.remove(&execution_id).unwrap_or_default();
            rows.sort_by(|a, b| {
                a.updated_at
                    .cmp(&b.updated_at)
                    .then_with(|| a.attempt_id.cmp(&b.attempt_id))
            });
            let contract_id = StableId::new(rows[0].contract_id.clone())
                .map_err(|e| DurableError::Storage(e.to_string()))?;
            let instance_id = StableId::new(execution_id.clone())
                .map_err(|e| DurableError::Storage(e.to_string()))?;
            let instance = ExecutionInstance::from_persisted(&instance_id, &contract_id, &rows)?;
            self.instances
                .insert(instance.instance_id.clone(), instance);

            let mut recovery = InstanceRecovery {
                execution_id: instance_id.clone(),
                contract_id: contract_id.clone(),
                attempts: Vec::new(),
            };
            for row in &rows {
                let attempt_id = StableId::new(row.attempt_id.clone())
                    .map_err(|e| DurableError::Storage(e.to_string()))?;
                let key = IdempotencyKey::new(row.idempotency_key.clone());
                let before = row.state;
                let (mut after, mut action, mut reason) = if before.is_terminal() {
                    if before.is_unknown() {
                        (
                            before,
                            RecoveryAction::UnknownPreserved,
                            "the outcome is unknown and must not be downgraded to a failure without side effect"
                                .to_string(),
                        )
                    } else {
                        (
                            before,
                            RecoveryAction::None,
                            "the attempt is already terminal".to_string(),
                        )
                    }
                } else {
                    match row.effect_confirmed {
                        Some(false) => (
                            OutcomeState::FailedNoEffect,
                            RecoveryAction::RetrySafe,
                            "the intent was persisted but the side effect was never dispatched: a retry with the same idempotency key is safe"
                                .to_string(),
                        ),
                        _ => (
                            OutcomeState::ReconciliationRequired,
                            RecoveryAction::ReconciliationRequired,
                            "the side effect may have been applied: reconcile externally instead of redispatching"
                                .to_string(),
                        ),
                    }
                };
                if after != before {
                    if before.can_transition_to(after) {
                        self.apply_outcome(&instance_id, &attempt_id, after, row.effect_confirmed)?;
                        journal.persist_result(
                            &execution_id,
                            &row.attempt_id,
                            after,
                            row.effect_confirmed,
                            row.result_json.as_deref(),
                        )?;
                    } else {
                        after = before;
                        action = RecoveryAction::ManualReview;
                        reason = "the recorded state cannot be legally transitioned: manual review is required"
                            .to_string();
                    }
                }
                recovery.attempts.push(AttemptRecovery {
                    attempt_id,
                    idempotency_key: key,
                    before,
                    after,
                    action,
                    reason,
                });
            }
            report.instances.push(recovery);
        }
        Ok(report)
    }
}

/// Map an executor outcome onto the durable outcome state and the tri-state
/// side-effect confirmation.
fn outcome_to_durable_state(outcome: &ExecutionOutcome) -> (OutcomeState, Option<bool>) {
    match outcome.state() {
        OutcomeState::Succeeded => (OutcomeState::Succeeded, Some(true)),
        OutcomeState::FailedNoEffect => (OutcomeState::FailedNoEffect, Some(false)),
        OutcomeState::FailedWithEffect => (OutcomeState::FailedWithEffect, Some(true)),
        OutcomeState::Indeterminate => (OutcomeState::Indeterminate, None),
        OutcomeState::LostResponse => (OutcomeState::LostResponse, None),
        // The executor reported that nothing was applied.
        OutcomeState::NotStarted | OutcomeState::Rejected | OutcomeState::Cancelled => {
            (OutcomeState::FailedNoEffect, Some(false))
        }
        // Dispatched but the result is not known.
        OutcomeState::Started => (OutcomeState::Indeterminate, None),
        OutcomeState::ReconciliationRequired => (OutcomeState::ReconciliationRequired, None),
    }
}

impl ExecutionInstance {
    /// Rebuild an instance from durable journal records.
    pub fn from_persisted(
        instance_id: &StableId,
        contract_id: &StableId,
        rows: &[PersistedAttempt],
    ) -> Result<ExecutionInstance, DurableError> {
        let mut attempts = Vec::new();
        let mut consumed: Vec<IdempotencyKey> = Vec::new();
        for row in rows {
            let attempt_id = StableId::new(row.attempt_id.clone())
                .map_err(|e| DurableError::Storage(e.to_string()))?;
            let key = IdempotencyKey::new(row.idempotency_key.clone());
            if !consumed.contains(&key) {
                consumed.push(key.clone());
            }
            attempts.push(Attempt {
                attempt_id,
                status: row.state,
                started_at: Some(row.updated_at),
                completed_at: if row.state.is_terminal() {
                    Some(row.updated_at)
                } else {
                    None
                },
                external_effects: Vec::new(),
                reconciliation: None,
                lease_holder: None,
                lease_expires_at: None,
                max_retries: 3,
                retry_count: row.retry_count,
                idempotency_key: Some(key),
                terminal_reason: None,
                tool_call_id: None,
                effect_confirmed: row.effect_confirmed,
            });
        }
        Ok(ExecutionInstance {
            instance_id: instance_id.clone(),
            contract_id: contract_id.clone(),
            current_state: StableId::new("RECOVERED")
                .map_err(|e| DurableError::Storage(e.to_string()))?,
            attempts,
            checkpoints: Vec::new(),
            consumed_idempotency_keys: consumed,
            terminated: false,
        })
    }
}

/// A violation of the Durable Execution Contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DurableViolation {
    /// The referenced instance does not exist.
    MissingInstance(StableId),
    /// A terminal attempt lacks a completion timestamp.
    TerminalAttemptWithoutTimestamp(StableId),
    /// An unknown outcome lacks justification (no unconfirmed effect, no unreconciled state).
    UnjustifiedUnknown(StableId),
    /// Retry count exceeds max_retries.
    RetryLimitExceeded(StableId),
    /// A duplicate idempotency key was consumed.
    DuplicateIdempotencyKey(String),
    /// A terminated instance has a non-terminal latest attempt.
    TerminatedWithOpenAttempt(StableId),
    /// An unknown outcome was followed by another attempt without reconciliation.
    UnknownOutcomeRetried(StableId),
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
    use std::sync::Mutex;

    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn instance_id() -> StableId {
        StableId::new("inst:1").expect("valid")
    }

    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn contract_id() -> StableId {
        StableId::new("contract:1").expect("valid")
    }

    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn initial_state() -> StableId {
        StableId::new("CREATED").expect("valid")
    }

    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn attempt_id(n: u32) -> StableId {
        StableId::new(format!("attempt:{n}")).expect("valid")
    }

    /// In-memory journal used by the engine-level recovery tests.
    #[derive(Default)]
    struct MemoryJournal {
        rows: Mutex<Vec<PersistedAttempt>>,
    }

    impl MemoryJournal {
        #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
        fn rows(&self) -> Vec<PersistedAttempt> {
            self.rows.lock().expect("journal lock").clone()
        }
    }

    impl AttemptJournal for MemoryJournal {
        fn load_all_attempts(&self) -> Result<Vec<PersistedAttempt>, DurableError> {
            Ok(self.rows())
        }

        fn load_attempts(&self, execution_id: &str) -> Result<Vec<PersistedAttempt>, DurableError> {
            Ok(self
                .rows()
                .into_iter()
                .filter(|row| row.execution_id == execution_id)
                .collect())
        }

        #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
        fn persist_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
            let mut rows = self.rows.lock().expect("journal lock");
            if rows
                .iter()
                .any(|row| row.idempotency_key == attempt.idempotency_key)
            {
                return Err(DurableError::DuplicateIdempotencyKey(
                    attempt.idempotency_key.clone(),
                ));
            }
            rows.push(attempt.clone());
            Ok(())
        }

        #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
        fn persist_retry_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
            let mut rows = self.rows.lock().expect("journal lock");
            match rows
                .iter_mut()
                .find(|row| row.idempotency_key == attempt.idempotency_key)
            {
                Some(row) => {
                    *row = attempt.clone();
                    Ok(())
                }
                None => {
                    rows.push(attempt.clone());
                    Ok(())
                }
            }
        }

        #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
        fn mark_dispatch_started(
            &self,
            execution_id: &str,
            attempt_id: &str,
        ) -> Result<(), DurableError> {
            let mut rows = self.rows.lock().expect("journal lock");
            let row = rows
                .iter_mut()
                .find(|row| row.execution_id == execution_id && row.attempt_id == attempt_id)
                .ok_or_else(|| DurableError::Storage("the attempt is not persisted".to_string()))?;
            row.effect_confirmed = None;
            Ok(())
        }

        #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
        fn persist_result(
            &self,
            execution_id: &str,
            attempt_id: &str,
            state: OutcomeState,
            effect_confirmed: Option<bool>,
            result_json: Option<&str>,
        ) -> Result<(), DurableError> {
            let mut rows = self.rows.lock().expect("journal lock");
            let row = rows
                .iter_mut()
                .find(|row| row.execution_id == execution_id && row.attempt_id == attempt_id)
                .ok_or_else(|| DurableError::Storage("the attempt is not persisted".to_string()))?;
            row.state = state;
            row.effect_confirmed = effect_confirmed;
            row.result_json = result_json.map(|value| value.to_string());
            Ok(())
        }
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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

    // -----------------------------------------------------------------------
    // Outcome state machine (Issue #114)
    // -----------------------------------------------------------------------

    #[test]
    fn illegal_transition_is_rejected_by_the_transition_table() {
        assert!(OutcomeState::Started.can_transition_to(OutcomeState::Succeeded));
        assert!(!OutcomeState::Succeeded.can_transition_to(OutcomeState::Started));

        // The safety invariant: an unknown outcome is never downgraded to "no effect".
        assert!(
            !OutcomeState::Indeterminate.can_transition_to(OutcomeState::FailedNoEffect),
            "an unknown outcome must never be downgraded to FailedNoEffect"
        );
        assert!(
            !OutcomeState::LostResponse.can_transition_to(OutcomeState::FailedNoEffect),
            "a lost response must never be downgraded to FailedNoEffect"
        );
        assert!(matches!(
            OutcomeState::Indeterminate.transition_to(OutcomeState::FailedNoEffect),
            Err(DurableError::IllegalTransition { .. })
        ));
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn illegal_transition_leaves_the_recorded_state_unchanged() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");
        engine
            .mark_unknown(&instance_id(), "unknown".to_string())
            .expect("marked unknown");

        let result = engine.transition_attempt(&instance_id(), OutcomeState::FailedNoEffect);
        assert!(
            matches!(result, Err(DurableError::IllegalTransition { .. })),
            "an illegal transition must be refused"
        );
        let attempt = &engine.instance(&instance_id()).unwrap().attempts[0];
        assert_eq!(
            attempt.status,
            OutcomeState::Indeterminate,
            "a refused transition must not mutate the state"
        );
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn failed_with_effect_is_distinguishable_from_failed_no_effect() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        engine
            .start_attempt(&instance_id(), attempt_id(1), None)
            .expect("attempt starts");
        let failed = engine
            .fail_attempt_with_effect(&instance_id(), "the charge was applied".to_string())
            .expect("failed with effect");
        assert_eq!(failed.status, OutcomeState::FailedWithEffect);
        assert_ne!(
            failed.status,
            OutcomeState::FailedNoEffect,
            "a failure with a side effect must be distinguishable from one without"
        );
        assert!(
            !failed.status.is_retryable(),
            "a failure with a side effect must not be blindly retryable"
        );
        assert!(
            engine
                .retry_attempt(&instance_id(), attempt_id(2))
                .is_none(),
            "a failure with a side effect must not be retried before reconciliation"
        );
    }

    #[test]
    fn legacy_attempt_status_alias_still_works() {
        // The deprecated alias must keep compiling and keep its legacy names.
        let status: AttemptStatus = AttemptStatus::Running;
        assert_eq!(status, OutcomeState::Started);
        assert_eq!(AttemptStatus::Pending, OutcomeState::NotStarted);
        assert_eq!(AttemptStatus::Completed, OutcomeState::Succeeded);
        assert_eq!(AttemptStatus::Cancelled, OutcomeState::Cancelled);
        assert_eq!(AttemptStatus::Unknown, OutcomeState::Indeterminate);
        assert_ne!(AttemptStatus::Failed, OutcomeState::FailedWithEffect);
    }

    // -----------------------------------------------------------------------
    // Idempotency key (Issue #114)
    // -----------------------------------------------------------------------

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn idempotency_key_derivation_is_deterministic() {
        let first = IdempotencyKey::derive(&instance_id(), &contract_id(), "tc-1");
        let second = IdempotencyKey::derive(&instance_id(), &contract_id(), "tc-1");
        assert_eq!(first, second, "the derivation must be deterministic");
        assert_ne!(
            first,
            IdempotencyKey::derive(&instance_id(), &contract_id(), "tc-2"),
            "a different tool call must produce a different key"
        );
        assert_ne!(
            first,
            IdempotencyKey::derive(
                &StableId::new("inst:2").expect("valid"),
                &contract_id(),
                "tc-1"
            ),
            "a different instance must produce a different key"
        );
        assert!(first.as_str().starts_with(IdempotencyKey::PREFIX));
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn retry_reuses_the_same_idempotency_key() {
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        let first = engine
            .start_attempt_with_key(
                &instance_id(),
                attempt_id(1),
                IdempotencyKey::derive(&instance_id(), &contract_id(), "tc-1"),
            )
            .expect("first attempt");
        let key = first.idempotency_key.clone().expect("key");

        engine
            .fail_attempt_without_effect(&instance_id(), "transient".to_string())
            .expect("failed without effect");

        let retry = engine
            .retry_attempt_checked(&instance_id(), attempt_id(2))
            .expect("retry");
        assert_eq!(
            retry.idempotency_key.as_ref(),
            Some(&key),
            "a retry must carry the same idempotency key"
        );

        // The key stays registered: a second dispatch with it is refused.
        let instance = engine.instance(&instance_id()).expect("instance");
        assert!(
            instance
                .consumed_idempotency_keys
                .iter()
                .any(|consumed| consumed == &key),
            "the idempotency key must stay registered after the retry"
        );
        assert!(
            engine
                .start_attempt_with_key(&instance_id(), attempt_id(3), key.clone())
                .is_err(),
            "a second dispatch with the same key must be refused"
        );
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn derived_attempt_key_is_stable_across_a_restart() {
        let key = IdempotencyKey::derive(&instance_id(), &contract_id(), "tc-1");
        let rows = vec![PersistedAttempt {
            execution_id: instance_id().as_str().to_string(),
            attempt_id: attempt_id(1).as_str().to_string(),
            idempotency_key: key.as_str().to_string(),
            state: OutcomeState::FailedNoEffect,
            contract_id: contract_id().as_str().to_string(),
            intent_json: None,
            result_json: None,
            effect_confirmed: Some(false),
            updated_at: 42,
            retry_count: 0,
        }];
        let restored = ExecutionInstance::from_persisted(&instance_id(), &contract_id(), &rows)
            .expect("restored");
        assert_eq!(
            restored.attempts[0].idempotency_key.as_ref(),
            Some(&key),
            "the persisted key must survive the restart unchanged"
        );
        assert_eq!(
            IdempotencyKey::derive(&instance_id(), &contract_id(), "tc-1"),
            key,
            "the derived key must be identical after a restart"
        );
    }

    // -----------------------------------------------------------------------
    // Recovery (Issue #114)
    // -----------------------------------------------------------------------

    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn journal_with(state: OutcomeState, effect_confirmed: Option<bool>) -> MemoryJournal {
        let journal = MemoryJournal::default();
        journal
            .persist_intent(&PersistedAttempt {
                execution_id: instance_id().as_str().to_string(),
                attempt_id: attempt_id(1).as_str().to_string(),
                idempotency_key: IdempotencyKey::derive(&instance_id(), &contract_id(), "tc-1")
                    .as_str()
                    .to_string(),
                state: OutcomeState::Started,
                contract_id: contract_id().as_str().to_string(),
                intent_json: None,
                result_json: None,
                effect_confirmed: Some(false),
                updated_at: 1,
                retry_count: 0,
            })
            .expect("intent persisted");
        {
            let mut rows = journal.rows.lock().expect("lock");
            let row = rows.first_mut().expect("row");
            row.state = state;
            row.effect_confirmed = effect_confirmed;
        }
        journal
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn recovery_of_an_undispatched_attempt_is_retry_safe() {
        let journal = journal_with(OutcomeState::Started, Some(false));
        let mut engine = DurableEngine::new();
        let report = engine.recover(&journal).expect("recovery");
        let attempt = &report.instances[0].attempts[0];
        assert_eq!(attempt.action, RecoveryAction::RetrySafe);
        assert_eq!(attempt.after, OutcomeState::FailedNoEffect);
        assert!(report.has_retry_safe_attempt());
        assert!(!report.requires_reconciliation());
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn recovery_of_an_unknown_effect_requires_reconciliation() {
        let journal = journal_with(OutcomeState::Started, None);
        let mut engine = DurableEngine::new();
        let report = engine.recover(&journal).expect("recovery");
        let attempt = &report.instances[0].attempts[0];
        assert_eq!(attempt.action, RecoveryAction::ReconciliationRequired);
        assert_eq!(attempt.after, OutcomeState::ReconciliationRequired);
        assert!(report.requires_reconciliation());

        // The restored attempt must not be retryable: the side effect may have run.
        let restored = engine.instance(&instance_id()).expect("instance");
        assert_eq!(
            restored.attempts[0].status,
            OutcomeState::ReconciliationRequired
        );
        assert!(
            engine
                .retry_attempt(&instance_id(), attempt_id(2))
                .is_none(),
            "a reconciliation-required attempt must not be retried"
        );
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn recovery_never_downgrades_an_unknown_outcome() {
        let journal = journal_with(OutcomeState::Indeterminate, None);
        let mut engine = DurableEngine::new();
        let report = engine.recover(&journal).expect("recovery");
        let attempt = &report.instances[0].attempts[0];
        assert_eq!(attempt.action, RecoveryAction::UnknownPreserved);
        assert_eq!(
            attempt.after,
            OutcomeState::Indeterminate,
            "an unknown outcome must never be downgraded to FailedNoEffect"
        );
        assert_ne!(attempt.after, OutcomeState::FailedNoEffect);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn recovery_never_dispatches_a_side_effect() {
        let journal = MemoryJournal::default();
        let mut engine = DurableEngine::new();
        engine.create_instance(instance_id(), contract_id(), initial_state());
        let mut dispatched = 0u32;
        let mut effect = || {
            dispatched += 1;
            ExecutionOutcome::Succeeded {
                output: "ok".to_string(),
            }
        };
        let report = engine
            .dispatch_durably(&journal, &instance_id(), attempt_id(1), "tc-1", &mut effect)
            .expect("dispatch");
        assert_eq!(dispatched, 1);
        assert_eq!(report.state, OutcomeState::Succeeded);
        // A second recovery run must not dispatch anything again.
        let report = engine.recover(&journal).expect("recovery");
        assert_eq!(dispatched, 1, "recovery must never dispatch a side effect");
        assert_eq!(
            report.instances[0].attempts[0].action,
            RecoveryAction::None,
            "a completed attempt needs no recovery"
        );
    }
}

//! Durable Execution crash-window tests (Issue #114 / ABE-REV-019).
//!
//! One test per crash window, driven against the **real** SQLite execution store
//! (`abe-storage::execution_store`). Every crash is simulated by failing a
//! durable write, so the durable facts on disk are exactly the facts a crashed
//! process would have left behind. Recovery always runs in a **new** engine
//! instance over a **reopened** store, i.e. it exercises a real process boundary
//! rather than an in-memory simulation.
//!
//! The ordering contract under test (the single source of truth for crash
//! windows) is:
//!
//! **persist intent and COMMIT → dispatch the side effect → persist result and COMMIT**

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use abe_conformance::durable_execution::{
    AttemptJournal, DurableEngine, DurableError, OutcomeState, PersistedAttempt, RecoveryAction,
};
use abe_conformance::ExecutionOutcome;
use abe_core::StableId;
use abe_storage::execution_store::ExecutionStore;

/// The durable write at which the simulated crash happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FaultPoint {
    /// Crash before the intent write is committed.
    Intent,
    /// Crash after the intent write, before the side effect is dispatched.
    DispatchMarker,
    /// Crash after the side effect, before the result is persisted.
    Result,
}

/// Journal wrapper that fails one durable write (the simulated crash).
struct FaultJournal {
    store: ExecutionStore,
    fault: FaultPoint,
}

impl FaultJournal {
    fn new(store: ExecutionStore, fault: FaultPoint) -> Self {
        Self { store, fault }
    }

    fn crash(&self, point: FaultPoint, message: &str) -> Result<(), DurableError> {
        if self.fault == point {
            return Err(DurableError::Storage(message.to_string()));
        }
        Ok(())
    }
}

impl AttemptJournal for FaultJournal {
    fn load_all_attempts(&self) -> Result<Vec<PersistedAttempt>, DurableError> {
        self.store.load_all_attempts()
    }

    fn load_attempts(&self, execution_id: &str) -> Result<Vec<PersistedAttempt>, DurableError> {
        self.store.load_attempts(execution_id)
    }

    fn persist_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
        self.crash(
            FaultPoint::Intent,
            "simulated crash before the intent write",
        )?;
        self.store.persist_intent(attempt)
    }

    fn persist_retry_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
        self.crash(
            FaultPoint::Intent,
            "simulated crash before the intent write",
        )?;
        self.store.persist_retry_intent(attempt)
    }

    fn mark_dispatch_started(
        &self,
        execution_id: &str,
        attempt_id: &str,
    ) -> Result<(), DurableError> {
        self.crash(
            FaultPoint::DispatchMarker,
            "simulated crash after the intent write, before the side effect",
        )?;
        self.store.mark_dispatch_started(execution_id, attempt_id)
    }

    fn persist_result(
        &self,
        execution_id: &str,
        attempt_id: &str,
        state: OutcomeState,
        effect_confirmed: Option<bool>,
        result_json: Option<&str>,
    ) -> Result<(), DurableError> {
        self.crash(
            FaultPoint::Result,
            "simulated crash after the side effect, before the result write",
        )?;
        self.store.persist_result(
            execution_id,
            attempt_id,
            state,
            effect_confirmed,
            result_json,
        )
    }
}

fn instance_id() -> StableId {
    StableId::new("inst:durable").expect("valid")
}

fn contract_id() -> StableId {
    StableId::new("contract:durable").expect("valid")
}

fn initial_state() -> StableId {
    StableId::new("CREATED").expect("valid")
}

fn attempt_id(n: u32) -> StableId {
    StableId::new(format!("attempt:{n}")).expect("valid")
}

/// A fresh on-disk store path (one per test).
fn store_path(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "abe-t2-durable-{}-{name}.sqlite",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    path
}

/// An engine with one instance.
fn engine() -> DurableEngine {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());
    engine
}

/// Crash window 1: the crash happens **before the intent write**.
///
/// Expected: nothing was dispatched, no side effect happened, and the durable
/// store holds no intent row at all.
#[test]
fn crash_before_intent_write_leaves_no_trace_and_no_side_effect() {
    let path = store_path("before-intent");
    let store = ExecutionStore::open(&path).expect("store");
    let journal = FaultJournal::new(store, FaultPoint::Intent);

    let mut engine = engine();
    let effects = AtomicU32::new(0);
    let mut effect = || {
        effects.fetch_add(1, Ordering::SeqCst);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };

    let result =
        engine.dispatch_durably(&journal, &instance_id(), attempt_id(1), "tc-1", &mut effect);
    assert!(
        result.is_err(),
        "the crash must abort the dispatch before the intent is durable"
    );
    assert_eq!(
        effects.load(Ordering::SeqCst),
        0,
        "no side effect may have happened"
    );

    // A fresh process sees no intent row.
    let reopened = ExecutionStore::open(&path).expect("reopen");
    assert_eq!(
        reopened.attempt_count().expect("count"),
        0,
        "no intent may be persisted before the crash"
    );
    let _ = std::fs::remove_file(&path);
}

/// Crash window 2: the crash happens **after the intent write, before the side
/// effect**.
///
/// Expected: recovery identifies "not dispatched", a retry is safe, and the retry
/// carries the **unchanged** idempotency key.
#[test]
fn crash_after_intent_write_before_side_effect_allows_a_safe_retry_with_the_same_key() {
    let path = store_path("after-intent");
    let store = ExecutionStore::open(&path).expect("store");
    let journal = FaultJournal::new(store, FaultPoint::DispatchMarker);

    let mut engine = engine();
    let effects = AtomicU32::new(0);
    let mut effect = || {
        effects.fetch_add(1, Ordering::SeqCst);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };

    let result =
        engine.dispatch_durably(&journal, &instance_id(), attempt_id(1), "tc-1", &mut effect);
    assert!(result.is_err(), "the crash must abort the dispatch");
    assert_eq!(
        effects.load(Ordering::SeqCst),
        0,
        "the side effect must not have been dispatched"
    );

    // Restart: a new store handle over the same file and a new engine.
    let reopened = ExecutionStore::open(&path).expect("reopen");
    let mut recovered = DurableEngine::new();
    let report = recovered.recover(&reopened).expect("recovery");
    let attempt = &report.instances[0].attempts[0];
    assert_eq!(
        attempt.action,
        RecoveryAction::RetrySafe,
        "recovery must identify that the side effect was never dispatched"
    );
    assert_eq!(attempt.after, OutcomeState::FailedNoEffect);
    assert!(report.has_retry_safe_attempt());
    assert!(!report.requires_reconciliation());
    let key = attempt.idempotency_key.clone();

    // The retry is safe: it reuses the key of the original dispatch and updates
    // the same durable record (one dispatch, one key).
    let mut effect = || {
        effects.fetch_add(1, Ordering::SeqCst);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };
    let dispatch = recovered
        .dispatch_durably(
            &reopened,
            &instance_id(),
            attempt_id(2),
            "tc-1",
            &mut effect,
        )
        .expect("the retry must succeed");
    assert_eq!(
        dispatch.idempotency_key, key,
        "the retry must reuse the idempotency key"
    );
    assert_eq!(dispatch.state, OutcomeState::Succeeded);
    assert_eq!(effects.load(Ordering::SeqCst), 1);
    assert_eq!(
        reopened.attempt_count().expect("count"),
        1,
        "the retry must update the same dispatch record, not create a second one"
    );
    let attempts = &recovered
        .instance(&instance_id())
        .expect("instance")
        .attempts;
    assert_eq!(
        attempts.len(),
        2,
        "the retry is a second attempt of one dispatch"
    );
    assert_eq!(
        attempts[1].idempotency_key.as_ref(),
        Some(&key),
        "the retry attempt must carry the unchanged idempotency key"
    );
    let _ = std::fs::remove_file(&path);
}

/// Crash window 3: the crash happens **after the side effect, before the result
/// is persisted**.
///
/// Expected: recovery lands in `ReconciliationRequired`, never declares success,
/// and never redispatches the side effect.
#[test]
fn crash_after_side_effect_before_result_requires_reconciliation() {
    let path = store_path("after-effect");
    let store = ExecutionStore::open(&path).expect("store");
    let journal = FaultJournal::new(store, FaultPoint::Result);

    let mut engine = engine();
    let effects = AtomicU32::new(0);
    let mut effect = || {
        effects.fetch_add(1, Ordering::SeqCst);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };

    let result =
        engine.dispatch_durably(&journal, &instance_id(), attempt_id(1), "tc-1", &mut effect);
    assert!(result.is_err(), "the crash must abort the dispatch");
    assert_eq!(
        effects.load(Ordering::SeqCst),
        1,
        "the side effect did happen before the crash"
    );

    // Restart: recovery must not declare success.
    let reopened = ExecutionStore::open(&path).expect("reopen");
    let mut recovered = DurableEngine::new();
    let report = recovered.recover(&reopened).expect("recovery");
    let attempt = &report.instances[0].attempts[0];
    assert_eq!(
        attempt.action,
        RecoveryAction::ReconciliationRequired,
        "recovery must require external reconciliation"
    );
    assert_eq!(attempt.after, OutcomeState::ReconciliationRequired);
    assert_ne!(
        attempt.after,
        OutcomeState::Succeeded,
        "recovery must never declare success after a crash"
    );
    assert!(report.requires_reconciliation());

    // Recovery never dispatches, and the attempt is not retryable.
    assert_eq!(
        effects.load(Ordering::SeqCst),
        1,
        "recovery must never redispatch the side effect"
    );
    assert!(
        recovered
            .retry_attempt(&instance_id(), attempt_id(2))
            .is_none(),
        "an attempt that requires reconciliation must not be retried"
    );
    let _ = std::fs::remove_file(&path);
}

/// Crash window 4: the crash happens **before the result persistence while the
/// effect is already done**.
///
/// Expected: no blind duplicate execution — the consumed idempotency key blocks a
/// second dispatch of the same logical operation.
#[test]
fn crash_before_result_persistence_with_effect_done_never_duplicates_execution() {
    let path = store_path("no-duplicate");
    let store = ExecutionStore::open(&path).expect("store");
    let journal = FaultJournal::new(store, FaultPoint::Result);

    let mut engine = engine();
    let effects = AtomicU32::new(0);
    let mut effect = || {
        effects.fetch_add(1, Ordering::SeqCst);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };
    assert!(
        engine
            .dispatch_durably(&journal, &instance_id(), attempt_id(1), "tc-1", &mut effect)
            .is_err(),
        "the crash must abort the dispatch"
    );
    assert_eq!(effects.load(Ordering::SeqCst), 1);

    // Restart and recover.
    let reopened = ExecutionStore::open(&path).expect("reopen");
    let mut recovered = DurableEngine::new();
    recovered.recover(&reopened).expect("recovery");

    // A blind redispatch of the same logical operation must be refused.
    let mut second = || {
        effects.fetch_add(1, Ordering::SeqCst);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };
    let error = recovered
        .dispatch_durably(
            &reopened,
            &instance_id(),
            attempt_id(2),
            "tc-1",
            &mut second,
        )
        .expect_err("a blind duplicate dispatch must be refused");
    assert!(
        matches!(error, DurableError::DuplicateIdempotencyKey(_)),
        "the consumed idempotency key must block the duplicate dispatch, got {error:?}"
    );
    assert_eq!(
        effects.load(Ordering::SeqCst),
        1,
        "the side effect must never be executed twice"
    );
    let _ = std::fs::remove_file(&path);
}

/// Crash window 5: a **network timeout**.
///
/// Expected: the outcome is `Indeterminate` — neither a success nor a failure —
/// and the persisted record keeps that uncertainty.
#[test]
fn network_timeout_is_indeterminate_and_neither_success_nor_failure() {
    let store = ExecutionStore::in_memory().expect("store");
    let mut engine = engine();

    // The external call times out: the side effect may have been applied, the
    // result is unknown.
    let mut effect = || ExecutionOutcome::Indeterminate;
    let dispatch = engine
        .dispatch_durably(&store, &instance_id(), attempt_id(1), "tc-1", &mut effect)
        .expect("dispatch");
    assert_eq!(dispatch.state, OutcomeState::Indeterminate);
    assert_ne!(dispatch.state, OutcomeState::Succeeded);
    assert_ne!(dispatch.state, OutcomeState::FailedNoEffect);
    assert_ne!(dispatch.state, OutcomeState::FailedWithEffect);
    assert_eq!(
        dispatch.effect_confirmed, None,
        "a timeout leaves the side effect unconfirmed"
    );

    // The persisted record keeps the uncertainty.
    let rows = store.load_attempts("inst:durable").expect("rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, OutcomeState::Indeterminate);
    assert_eq!(rows[0].effect_confirmed, None);

    // An unknown outcome must not be retried automatically (P4).
    assert!(
        engine
            .retry_attempt(&instance_id(), attempt_id(2))
            .is_none(),
        "an indeterminate outcome must not be retried automatically"
    );

    // Recovery must preserve the unknown outcome, never downgrade it.
    let mut recovered = DurableEngine::new();
    let report = recovered.recover(&store).expect("recovery");
    let attempt = &report.instances[0].attempts[0];
    assert_eq!(attempt.action, RecoveryAction::UnknownPreserved);
    assert_eq!(attempt.after, OutcomeState::Indeterminate);
    assert_ne!(
        attempt.after,
        OutcomeState::FailedNoEffect,
        "an indeterminate outcome must never be downgraded to a failure without side effect"
    );
}

/// Crash window 6: **across a retry** the idempotency key must be identical every
/// time.
#[test]
fn idempotency_key_is_identical_across_retries() {
    let path = store_path("stable-key");
    let store = ExecutionStore::open(&path).expect("store");
    let mut engine = engine();

    // The first dispatch fails before the side effect.
    let mut effect = || ExecutionOutcome::FailedNoEffect {
        error: "connection refused".to_string(),
    };
    let first = engine
        .dispatch_durably(&store, &instance_id(), attempt_id(1), "tc-1", &mut effect)
        .expect("dispatch");
    assert_eq!(first.state, OutcomeState::FailedNoEffect);
    let key = first.idempotency_key.clone();

    // The retry must carry the very same key.
    let mut effect = || ExecutionOutcome::Succeeded {
        output: "ok".to_string(),
    };
    let second = engine
        .dispatch_durably(&store, &instance_id(), attempt_id(2), "tc-1", &mut effect)
        .expect("retry dispatch");
    assert_eq!(
        second.idempotency_key, key,
        "the idempotency key must be identical across a retry"
    );

    // The store holds exactly one dispatch record, carrying that key.
    let rows = store.load_attempts("inst:durable").expect("rows");
    assert_eq!(rows.len(), 1, "a retry must not create a second dispatch");
    assert_eq!(rows[0].idempotency_key, key.as_str());
    assert_eq!(
        store
            .find_by_key(key.as_str())
            .expect("lookup")
            .expect("the key must be recorded")
            .idempotency_key,
        key.as_str()
    );
    let _ = std::fs::remove_file(&path);
}

/// Persistence round trip: an instance written by one process must be readable by
/// a **new** process (new store handle, new engine instance).
#[test]
fn persisted_state_survives_a_process_restart() {
    let path = store_path("round-trip");
    {
        let store = ExecutionStore::open(&path).expect("store");
        let mut engine = engine();
        let mut effect = || ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        };
        let dispatch = engine
            .dispatch_durably(&store, &instance_id(), attempt_id(1), "tc-1", &mut effect)
            .expect("dispatch");
        assert_eq!(dispatch.state, OutcomeState::Succeeded);
    } // the store handle is dropped: the process ends here.

    // A new process: new store handle, new engine instance.
    let reopened = ExecutionStore::open(&path).expect("reopen");
    let mut recovered = DurableEngine::new();
    let report = recovered.recover(&reopened).expect("recovery");
    let attempt = &report.instances[0].attempts[0];
    assert_eq!(attempt.after, OutcomeState::Succeeded);
    assert_eq!(attempt.action, RecoveryAction::None);

    let instance = recovered.instance(&instance_id()).expect("instance");
    assert_eq!(instance.attempts.len(), 1);
    assert_eq!(instance.attempts[0].status, OutcomeState::Succeeded);
    assert_eq!(instance.attempts[0].effect_confirmed, Some(true));
    assert_eq!(instance.contract_id, contract_id());
    assert!(
        instance
            .consumed_idempotency_keys
            .iter()
            .any(|key| key.as_str().starts_with("ik-")),
        "the consumed idempotency key must survive the restart"
    );

    // The key is still consumed after the restart: a duplicate dispatch is refused.
    assert!(
        recovered
            .start_attempt_with_key(
                &instance_id(),
                attempt_id(2),
                instance.consumed_idempotency_keys[0].clone()
            )
            .is_err(),
        "the idempotency key must stay consumed after a restart"
    );
    let _ = std::fs::remove_file(&path);
}

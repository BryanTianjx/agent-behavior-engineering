//! Durable Execution Contract negative / boundary tests (TD-011 / TD-012 / TD-013).
//!
//! TD-011 幂等键作用域表：幂等键由 `(instance_id, contract_id, tool_call_id)` 决定，
//! 稳定跨重启；重复提交相同键被拒绝（DuplicateIdempotencyKey）；重复恢复不产生
//! 重复副作用（retry 复用原 key，不新增消费记录）。
//!
//! TD-012 6 态恢复语义：
//!   - ExecutionOutcome 新增 `ReconciliationRequired`，映射到
//!     `OutcomeState::ReconciliationRequired`（TD-012 所需第六态）。
//!   - 部分完成（FailedWithEffect / Indeterminate / LostResponse）必须落 PARTIAL，
//!     不得被整体覆盖为 Succeeded 或 FailedNoEffect。
//!   - 逐 ToolCall 结论独立：每个 attempt 的状态独立判定，一个 attempt 的
//!     unknown 不得自动导致整个 instance 被标记失败。
//!
//! TD-013 外部副作用幂等保障（exactly-once 限定）：
//!   - 跨两次恢复的同一逻辑调用复用同一幂等键，外部系统可见的副作用最多一次。
//!   - 措辞成文在 TD-013/TD-014 下，不新增第 29 个任务号。

#![forbid(unsafe_code)]

use abe_conformance::durable_execution::{
    DurableEngine, DurableError, IdempotencyKey, OutcomeState, PersistedAttempt,
};
use abe_conformance::runtime::ExecutionOutcome;
use abe_core::StableId;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

fn instance_id() -> StableId {
    StableId::new("inst:td11").expect("valid")
}

fn contract_id() -> StableId {
    StableId::new("contract:td11").expect("valid")
}

fn initial_state() -> StableId {
    StableId::new("CREATED").expect("valid")
}

fn attempt_id(n: u32) -> StableId {
    StableId::new(format!("attempt:{n}")).expect("valid")
}

/// 两次逻辑调用使用相同的 `(instance_id, contract_id, tool_call_id)`，必须推导出
/// 相同的幂等键（TD-011 作用域稳定）。
#[test]
fn idempotency_key_is_stable_across_restart() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());

    let key_first = IdempotencyKey::derive(&instance_id(), &contract_id(), "tool_call:read_file");
    let key_second = IdempotencyKey::derive(&instance_id(), &contract_id(), "tool_call:read_file");
    assert_eq!(key_first, key_second);

    // 不同 tool_call_id 必须产生不同键（作用域区分）。
    let key_other = IdempotencyKey::derive(&instance_id(), &contract_id(), "tool_call:write_file");
    assert_ne!(key_first, key_other);
}

/// 相同幂等键的重复提交被拒绝（TD-011 重复提交无重复副作用）。
#[test]
fn duplicate_idempotency_key_is_rejected() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());

    engine
        .start_attempt(&instance_id(), attempt_id(1), Some("ik-dup"))
        .expect("first attempt starts");
    let second = engine.start_attempt(&instance_id(), attempt_id(2), Some("ik-dup"));
    assert!(
        second.is_none(),
        "duplicate idempotency key must be rejected (at-least-once dedup)"
    );
}

/// start_attempt_with_key 对已消费的键返回 DuplicateIdempotencyKey（TD-011）。
#[test]
fn start_attempt_with_consumed_key_returns_duplicate_error() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());

    engine
        .start_attempt_with_key(&instance_id(), attempt_id(1), IdempotencyKey::new("ik-x"))
        .expect("first attempt starts");
    let err = engine
        .start_attempt_with_key(&instance_id(), attempt_id(2), IdempotencyKey::new("ik-x"))
        .unwrap_err();
    assert!(
        matches!(err, DurableError::DuplicateIdempotencyKey(_)),
        "expect DuplicateIdempotencyKey, got {err:?}"
    );
}

/// 重复恢复不产生重复副作用：retry 复用原幂等键，retry_count 递增，不新增
/// 消费记录（TD-011 / TD-013 exactly-once）。
#[test]
fn retry_reuses_idempotency_key_without_new_consumption() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());

    let first = engine
        .start_attempt_with_key(
            &instance_id(),
            attempt_id(1),
            IdempotencyKey::new("ik-retry"),
        )
        .expect("first attempt starts");
    assert_eq!(first.retry_count, 0);

    // 先失败（无副作用），再重试：复用同一键，retry_count +1。
    engine
        .fail_attempt_without_effect(&instance_id(), "transient".to_string())
        .expect("fail without effect");
    let retried = engine
        .retry_attempt(&instance_id(), attempt_id(2))
        .expect("retry starts");
    assert_eq!(retried.retry_count, 1);
    assert_eq!(
        retried.idempotency_key.as_deref(),
        Some("ik-retry"),
        "retry must reuse the original idempotency key"
    );

    // 同一键仍只被消费一次：再次 start_attempt_with_key 必须被拒。
    let dup = engine.start_attempt_with_key(
        &instance_id(),
        attempt_id(3),
        IdempotencyKey::new("ik-retry"),
    );
    assert!(dup.is_err(), "retried key must still be consumed once");
}

/// 已终止的 instance 拒绝新的 attempt（TD-012 终态不可再变更）。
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

/// TD-012：ExecutionOutcome::ReconciliationRequired 映射到
/// OutcomeState::ReconciliationRequired，且该状态为 unknown（不得被 downgrade 为
/// FailedNoEffect）。
#[test]
fn reconciliation_required_is_unknown_not_downgraded() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());
    engine
        .start_attempt(&instance_id(), attempt_id(1), None)
        .expect("attempt starts");

    let attempt = engine
        .mark_reconciliation_required(&instance_id(), "external effect uncertain".to_string())
        .expect("marked reconciliation required");
    assert_eq!(
        attempt.status,
        OutcomeState::ReconciliationRequired,
        "mark_reconciliation_required must yield ReconciliationRequired"
    );

    // ReconciliationRequired 是 unknown：不可 downgrade 为 FailedNoEffect。
    let err = engine.transition_attempt(&instance_id(), OutcomeState::FailedNoEffect);
    assert!(
        err.is_err(),
        "ReconciliationRequired -> FailedNoEffect must be illegal"
    );
    assert!(
        matches!(err.unwrap_err(), DurableError::IllegalTransition { .. }),
        "expect IllegalTransition"
    );

    // effect_confirmed 必须为 None（三态 unknown），表示副作用未确认。
    assert!(
        attempt.effect_confirmed.is_none(),
        "ReconciliationRequired must have effect_confirmed = None, got {:?}",
        attempt.effect_confirmed
    );
}

/// TD-012：部分完成（FailedWithEffect / Indeterminate / LostResponse）必须落
/// PARTUAL（非 Succeeded、非 FailedNoEffect），逐 ToolCall 独立判定。
#[test]
fn partial_completion_lands_partial_not_conformant() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());

    // FailedWithEffect：有副作用可能已发生，不可 retry，必须等待对齐。
    engine
        .start_attempt(&instance_id(), attempt_id(1), None)
        .expect("attempt starts");
    let attempt = engine
        .fail_attempt_with_effect(&instance_id(), "wrote then failed".to_string())
        .expect("failed with effect");
    assert_eq!(
        attempt.status,
        OutcomeState::FailedWithEffect,
        "FailedWithEffect must not collapse to FailedNoEffect"
    );
    assert!(
        !attempt.status.is_retryable(),
        "FailedWithEffect is not retryable"
    );

    // Indeterminate：unknown，不可 blind retry。
    engine
        .start_attempt(&instance_id(), attempt_id(2), None)
        .expect("second attempt starts");
    let attempt = engine
        .mark_unknown(&instance_id(), "timeout before confirmation".to_string())
        .expect("marked indeterminate");
    assert_eq!(
        attempt.status,
        OutcomeState::Indeterminate,
        "Indeterminate is the unknown state"
    );
    assert!(
        !attempt.status.is_retryable(),
        "Indeterminate is not retryable"
    );

    // LostResponse：unknown 的一种，同样不可 retry。
    engine
        .start_attempt(&instance_id(), attempt_id(3), None)
        .expect("third attempt starts");
    let attempt = engine
        .mark_lost_response(&instance_id(), "response lost".to_string())
        .expect("marked lost response");
    assert_eq!(
        attempt.status,
        OutcomeState::LostResponse,
        "LostResponse is the unknown state"
    );
}

/// TD-012：逐 ToolCall 结论独立 —— 一个 attempt 的 unknown 不得自动导致整个
/// instance 被标记为失败；每个 attempt 有独立状态与独立 retry 决策。
#[test]
fn per_toolcall_conclusion_is_independent() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());

    // attempt 1：未知，不 retry。
    engine
        .start_attempt(&instance_id(), attempt_id(1), None)
        .expect("attempt 1 starts");
    engine
        .mark_unknown(&instance_id(), "tool 1 unknown".to_string())
        .expect("tool 1 unknown");

    // attempt 2：正常完成，独立于 attempt 1 的 unknown。
    engine
        .start_attempt(&instance_id(), attempt_id(2), None)
        .expect("attempt 2 starts");
    let attempt = engine
        .complete_attempt(&instance_id())
        .expect("attempt 2 completes");
    assert_eq!(attempt.status, OutcomeState::Succeeded);

    // instance 仍有 attempt 1 的 unknown，但 attempt 2 已成功：逐 ToolCall 独立，
    // 整体不因 attempt 1 而判 Conforming/NonConforming。
    let instance = engine.instance(&instance_id()).expect("instance exists");
    let statuses: Vec<OutcomeState> = instance.attempts.iter().map(|a| a.status).collect();
    assert!(
        statuses.contains(&OutcomeState::Indeterminate),
        "attempt 1 unknown preserved: {statuses:?}"
    );
    assert!(
        statuses.contains(&OutcomeState::Succeeded),
        "attempt 2 succeeded independently: {statuses:?}"
    );
}

/// The durable-write step a crash is injected at.
///
/// The ordering contract of `dispatch_durably` is
/// `persist intent → open dispatch window → dispatch side effect → persist result`,
/// so every step is a distinct crash window with a distinct durable remainder.
/// Injecting at one step must not be confused with injecting at another:
/// only the step that opens the dispatch window turns "no effect" into
/// "unknown".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FaultPoint {
    /// Step 1 — the intent is not durable yet.
    PersistIntent,
    /// Step 2 — the intent is durable, the dispatch window is not open.
    MarkDispatchStarted,
    /// Step 4 — the side effect was applied, the result is not durable.
    PersistResult,
}

/// A journal that loses exactly one durable write: the write at `fault` fails
/// once, and every later write succeeds.
///
/// The one-shot semantics model a real crash precisely. The process that
/// crashed dies *at* write N — the writes before N are committed and the
/// write at N is not — and the **restarted** process talks to a healthy
/// journal. Failing every write at once would only ever exercise the first
/// write and would hide every later recovery state.
struct CrashingJournal {
    fault: Option<FaultPoint>,
    fired: AtomicBool,
    rows: Mutex<Vec<PersistedAttempt>>,
    log: Arc<Mutex<Vec<String>>>,
}

impl CrashingJournal {
    fn new(fault: Option<FaultPoint>) -> Self {
        Self::with_log(fault, Arc::new(Mutex::new(Vec::new())))
    }

    fn with_log(fault: Option<FaultPoint>, log: Arc<Mutex<Vec<String>>>) -> Self {
        Self {
            fault,
            fired: AtomicBool::new(false),
            rows: Mutex::new(Vec::new()),
            log,
        }
    }

    fn rows(&self) -> Vec<PersistedAttempt> {
        self.rows.lock().expect("journal lock").clone()
    }

    /// The observed order of durable writes, and of the side effect itself.
    fn sequence(&self) -> Vec<String> {
        self.log.lock().expect("journal lock").clone()
    }

    fn record(&self, step: &str) {
        self.log
            .lock()
            .expect("journal lock")
            .push(step.to_string());
    }

    /// Fail once if `step` is the injected fault point.
    fn should_fail(&self, step: FaultPoint) -> bool {
        self.fault == Some(step) && !self.fired.swap(true, Ordering::SeqCst)
    }
}

impl abe_conformance::durable_execution::AttemptJournal for CrashingJournal {
    fn load_all_attempts(&self) -> Result<Vec<PersistedAttempt>, DurableError> {
        Ok(self.rows())
    }

    fn load_attempts(&self, _execution_id: &str) -> Result<Vec<PersistedAttempt>, DurableError> {
        Ok(self.rows())
    }

    fn persist_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
        self.record("persist_intent");
        if self.should_fail(FaultPoint::PersistIntent) {
            return Err(DurableError::Storage(
                "crash injected at persist_intent".to_string(),
            ));
        }
        let mut rows = self.rows.lock().expect("journal lock");
        if rows
            .iter()
            .any(|r| r.idempotency_key == attempt.idempotency_key)
        {
            return Err(DurableError::DuplicateIdempotencyKey(
                attempt.idempotency_key.clone(),
            ));
        }
        rows.push(attempt.clone());
        Ok(())
    }

    fn persist_retry_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
        self.record("persist_retry_intent");
        if self.should_fail(FaultPoint::PersistIntent) {
            return Err(DurableError::Storage(
                "crash injected at persist_retry_intent".to_string(),
            ));
        }
        let mut rows = self.rows.lock().expect("journal lock");
        match rows
            .iter_mut()
            .find(|r| r.idempotency_key == attempt.idempotency_key)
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

    fn mark_dispatch_started(
        &self,
        execution_id: &str,
        attempt_id: &str,
    ) -> Result<(), DurableError> {
        self.record("mark_dispatch_started");
        if self.should_fail(FaultPoint::MarkDispatchStarted) {
            return Err(DurableError::Storage(
                "crash injected at mark_dispatch_started".to_string(),
            ));
        }
        let mut rows = self.rows.lock().expect("journal lock");
        let row = rows
            .iter_mut()
            .find(|r| r.execution_id == execution_id && r.attempt_id == attempt_id)
            .ok_or_else(|| {
                DurableError::Storage(format!("attempt {attempt_id} is not persisted"))
            })?;
        // The dispatch window is open: from here on the side effect may have
        // been applied, so "no effect" is no longer provable.
        row.effect_confirmed = None;
        Ok(())
    }

    fn persist_result(
        &self,
        execution_id: &str,
        attempt_id: &str,
        state: OutcomeState,
        effect_confirmed: Option<bool>,
        result_json: Option<&str>,
    ) -> Result<(), DurableError> {
        self.record("persist_result");
        if self.should_fail(FaultPoint::PersistResult) {
            return Err(DurableError::Storage(
                "crash injected at persist_result".to_string(),
            ));
        }
        let mut rows = self.rows.lock().expect("journal lock");
        let row = rows
            .iter_mut()
            .find(|r| r.execution_id == execution_id && r.attempt_id == attempt_id)
            .ok_or_else(|| {
                DurableError::Storage(format!("attempt {attempt_id} is not persisted"))
            })?;
        row.state = state;
        row.effect_confirmed = effect_confirmed;
        row.result_json = result_json.map(|v| v.to_string());
        Ok(())
    }
}

/// TD-013 · the ordering contract itself — the dispatch window must open
/// **before** the side effect is applied, and the result must be persisted
/// **after** it.
///
/// This is the property that makes "at most one side effect" enforceable. If
/// the window opened only *after* the side effect, a crash in between would
/// leave the durable record saying "no effect" and recovery would retry a
/// side effect that already happened. The sequence is asserted here rather
/// than inferred from the states, so a reordering of the two calls is
/// detected even when every end state happens to look acceptable.
#[test]
fn the_dispatch_window_opens_before_the_side_effect_and_the_result_persists_after() {
    let log = Arc::new(Mutex::new(Vec::<String>::new()));
    let journal = CrashingJournal::with_log(None, Arc::clone(&log));
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());

    let mut effect = || {
        log.lock().expect("log lock").push("effect".to_string());
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };

    engine
        .dispatch_durably(
            &journal,
            &instance_id(),
            attempt_id(1),
            "tool_call:write",
            &mut effect,
        )
        .expect("the dispatch succeeds");

    assert_eq!(
        journal.sequence(),
        vec![
            "persist_intent",
            "mark_dispatch_started",
            "effect",
            "persist_result"
        ],
        "the dispatch window must open before the side effect, and the result must persist after it"
    );
}

/// TD-013 · crash window 1 — the intent is not durable yet, so the side effect
/// must never be dispatched: recovery cannot prove anything about it.
#[test]
fn crash_before_the_intent_is_durable_never_dispatches_the_side_effect() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());
    let journal = CrashingJournal::new(Some(FaultPoint::PersistIntent));
    let calls = Cell::new(0u32);
    let mut effect = || {
        calls.set(calls.get() + 1);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };

    let err = engine
        .dispatch_durably(
            &journal,
            &instance_id(),
            attempt_id(1),
            "tool_call:write",
            &mut effect,
        )
        .unwrap_err();
    assert!(
        matches!(err, DurableError::Storage(_)),
        "a failed durable write must abort the dispatch, got {err:?}"
    );
    assert_eq!(
        calls.get(),
        0,
        "the side effect must not be dispatched before the intent is durable"
    );
    assert!(
        journal.rows().is_empty(),
        "nothing may be durable after a crash at persist_intent"
    );
}

/// TD-011 / TD-013 · crash window 2 — the intent is durable but the dispatch
/// window never opened: the side effect provably did not happen, so recovery
/// may retry **with the same idempotency key**.
#[test]
fn crash_after_the_intent_but_before_the_dispatch_window_stays_retry_safe() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());
    let journal = CrashingJournal::new(Some(FaultPoint::MarkDispatchStarted));
    let calls = Cell::new(0u32);
    let mut effect = || {
        calls.set(calls.get() + 1);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };

    let err = engine
        .dispatch_durably(
            &journal,
            &instance_id(),
            attempt_id(1),
            "tool_call:write",
            &mut effect,
        )
        .unwrap_err();
    assert!(
        matches!(err, DurableError::Storage(_)),
        "a failed durable write must abort the dispatch, got {err:?}"
    );
    assert_eq!(
        calls.get(),
        0,
        "the dispatch window never opened, so no side effect may have been applied"
    );

    let rows = journal.rows();
    assert_eq!(rows.len(), 1, "the intent must be durable");
    assert_eq!(
        rows[0].effect_confirmed,
        Some(false),
        "the intent is durable and the side effect provably did not happen"
    );

    // A restart recovers the attempt as retry-safe — not as a failure with
    // effect and not as an unknown.
    let mut restarted = DurableEngine::new();
    let report = restarted.recover(&journal).expect("recovery runs");
    assert!(
        report.has_retry_safe_attempt(),
        "an undispatched attempt must be retry-safe"
    );
    assert!(
        !report.requires_reconciliation(),
        "an undispatched attempt needs no external reconciliation"
    );
    assert_eq!(
        report.instances[0].attempts[0].after,
        OutcomeState::FailedNoEffect,
        "recovery must land on FailedNoEffect for an undispatched attempt"
    );
}

/// TD-012 / TD-013 · crash window 3 — the dispatch window was opened and the
/// side effect was applied, but the result was never persisted: the outcome is
/// unknown and must require external reconciliation instead of a blind
/// redispatch.
#[test]
fn crash_after_the_dispatch_window_but_before_the_result_requires_reconciliation() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());
    let journal = CrashingJournal::new(Some(FaultPoint::PersistResult));
    let calls = Cell::new(0u32);
    let mut effect = || {
        calls.set(calls.get() + 1);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };

    let err = engine
        .dispatch_durably(
            &journal,
            &instance_id(),
            attempt_id(1),
            "tool_call:write",
            &mut effect,
        )
        .unwrap_err();
    assert!(
        matches!(err, DurableError::Storage(_)),
        "a failed durable write must abort the dispatch, got {err:?}"
    );
    assert_eq!(
        calls.get(),
        1,
        "the side effect was applied before the crash — it must not be applied again"
    );

    let rows = journal.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].effect_confirmed, None,
        "the dispatch window is open and the result was never persisted"
    );

    // A restart must not downgrade the unknown outcome and must not retry it.
    let mut restarted = DurableEngine::new();
    let report = restarted.recover(&journal).expect("recovery runs");
    assert!(
        report.requires_reconciliation(),
        "an applied-but-unrecorded side effect must require reconciliation"
    );
    assert!(
        !report.has_retry_safe_attempt(),
        "an applied-but-unrecorded side effect must never be retry-safe"
    );
    assert_eq!(
        report.instances[0].attempts[0].after,
        OutcomeState::ReconciliationRequired,
        "recovery must land on ReconciliationRequired, not on FailedNoEffect"
    );

    // And the redispatch a naive recovery would perform is refused, without
    // ever reaching the external side effect.
    let calls_after = Cell::new(0u32);
    let mut effect_after = || {
        calls_after.set(calls_after.get() + 1);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };
    let err = restarted
        .dispatch_durably(
            &journal,
            &instance_id(),
            attempt_id(2),
            "tool_call:write",
            &mut effect_after,
        )
        .unwrap_err();
    assert!(
        matches!(err, DurableError::DuplicateIdempotencyKey(_)),
        "the consumed idempotency key must refuse a blind redispatch, got {err:?}"
    );
    assert_eq!(
        calls_after.get(),
        0,
        "a blind redispatch must never reach the external side effect"
    );
}

/// TD-013 · exactly-once, with its limit stated: *at most one external side
/// effect per idempotency key*, across a process restart.
#[test]
fn the_same_logical_call_applies_at_most_one_side_effect_across_a_restart() {
    let mut engine = DurableEngine::new();
    engine.create_instance(instance_id(), contract_id(), initial_state());
    let journal = CrashingJournal::new(None);
    let calls = Cell::new(0u32);
    let mut effect = || {
        calls.set(calls.get() + 1);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };

    let dispatch = engine
        .dispatch_durably(
            &journal,
            &instance_id(),
            attempt_id(1),
            "tool_call:write",
            &mut effect,
        )
        .expect("the dispatch succeeds");
    assert_eq!(calls.get(), 1);
    assert_eq!(dispatch.state, OutcomeState::Succeeded);
    assert_eq!(dispatch.effect_confirmed, Some(true));

    // A restart replays the journal: the attempt is terminal and the key is
    // consumed.
    let mut restarted = DurableEngine::new();
    let report = restarted.recover(&journal).expect("recovery runs");
    assert!(!report.requires_reconciliation());
    assert!(
        !report.has_retry_safe_attempt(),
        "a completed attempt is not retry-safe"
    );

    // Re-dispatching the same logical call after the restart is refused, and
    // the external side effect is not applied a second time.
    let calls_after = Cell::new(0u32);
    let mut effect_after = || {
        calls_after.set(calls_after.get() + 1);
        ExecutionOutcome::Succeeded {
            output: "ok".to_string(),
        }
    };
    let err = restarted
        .dispatch_durably(
            &journal,
            &instance_id(),
            attempt_id(2),
            "tool_call:write",
            &mut effect_after,
        )
        .unwrap_err();
    assert!(
        matches!(err, DurableError::DuplicateIdempotencyKey(_)),
        "the consumed idempotency key must refuse a second dispatch, got {err:?}"
    );
    assert_eq!(
        calls_after.get(),
        0,
        "the external side effect must be applied at most once"
    );
}

/// TD-013 exactly-once：同一逻辑调用跨两次恢复，外部副作用最多一次。第一次
/// 恢复将 intent 标记为未 dispatch（effect_confirmed = Some(false)），retry 安全；
/// 第二次恢复若 dispatch window 已打开（effect_confirmed = None），必须进入
/// ReconciliationRequired，不得 blind redispatch。
#[test]
fn recovery_across_crash_does_not_redispatch_unknown() {
    #[derive(Default)]
    struct Journal {
        rows: Mutex<Vec<PersistedAttempt>>,
    }
    impl abe_conformance::durable_execution::AttemptJournal for Journal {
        fn load_all_attempts(&self) -> Result<Vec<PersistedAttempt>, DurableError> {
            Ok(self.rows.lock().expect("lock").clone())
        }
        fn load_attempts(
            &self,
            _execution_id: &str,
        ) -> Result<Vec<PersistedAttempt>, DurableError> {
            Ok(self.rows.lock().expect("lock").clone())
        }
        fn persist_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
            let mut rows = self.rows.lock().expect("lock");
            if rows
                .iter()
                .any(|r| r.idempotency_key == attempt.idempotency_key)
            {
                return Err(DurableError::DuplicateIdempotencyKey(
                    attempt.idempotency_key.clone(),
                ));
            }
            rows.push(attempt.clone());
            Ok(())
        }
        fn persist_retry_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
            let mut rows = self.rows.lock().expect("lock");
            match rows
                .iter_mut()
                .find(|r| r.idempotency_key == attempt.idempotency_key)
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
        fn mark_dispatch_started(
            &self,
            execution_id: &str,
            attempt_id: &str,
        ) -> Result<(), DurableError> {
            let mut rows = self.rows.lock().expect("lock");
            let row = rows
                .iter_mut()
                .find(|r| r.execution_id == execution_id && r.attempt_id == attempt_id)
                .ok_or_else(|| DurableError::Storage("not persisted".to_string()))?;
            row.effect_confirmed = None;
            Ok(())
        }
        fn persist_result(
            &self,
            execution_id: &str,
            attempt_id: &str,
            state: OutcomeState,
            effect_confirmed: Option<bool>,
            result_json: Option<&str>,
        ) -> Result<(), DurableError> {
            let mut rows = self.rows.lock().expect("lock");
            let row = rows
                .iter_mut()
                .find(|r| r.execution_id == execution_id && r.attempt_id == attempt_id)
                .ok_or_else(|| DurableError::Storage("not persisted".to_string()))?;
            row.state = state;
            row.effect_confirmed = effect_confirmed;
            row.result_json = result_json.map(|v| v.to_string());
            Ok(())
        }
    }

    let journal = Journal::default();
    let mut engine = DurableEngine::new();

    // 第一次恢复：intent 已持久，但 dispatch 尚未开始（effect_confirmed = Some(false)）。
    // 应进入 FailedNoEffect，retry 安全，复用同一幂等键。
    let rows = vec![PersistedAttempt {
        execution_id: instance_id().as_str().to_string(),
        attempt_id: attempt_id(1).as_str().to_string(),
        idempotency_key: "ik-once".to_string(),
        state: OutcomeState::Started,
        contract_id: contract_id().as_str().to_string(),
        intent_json: Some("{}".to_string()),
        result_json: None,
        effect_confirmed: Some(false),
        updated_at: 1,
        retry_count: 0,
    }];
    journal.rows.lock().expect("lock").extend(rows.clone());

    let report = engine.recover(&journal).expect("recover runs");
    assert!(
        report.has_retry_safe_attempt(),
        "intent-persisted-but-not-dispatched must be retry-safe"
    );

    // 第二次恢复：使用独立 journal，dispatch window 已打开（effect_confirmed = None），结果未持久。
    // 应进入 ReconciliationRequired，不得 blind redispatch。
    let rows2 = vec![PersistedAttempt {
        execution_id: instance_id().as_str().to_string(),
        attempt_id: attempt_id(1).as_str().to_string(),
        idempotency_key: "ik-once".to_string(),
        state: OutcomeState::Started,
        contract_id: contract_id().as_str().to_string(),
        intent_json: Some("{}".to_string()),
        result_json: None,
        effect_confirmed: None,
        updated_at: 2,
        retry_count: 0,
    }];
    let journal2 = Journal::default();
    journal2.rows.lock().expect("lock").extend(rows2);

    let mut engine2 = DurableEngine::new();
    let report2 = engine2.recover(&journal2).expect("recover runs");
    assert!(
        report2.requires_reconciliation(),
        "dispatch-window-opened-but-no-result must require reconciliation"
    );
    assert!(
        !report2.has_retry_safe_attempt(),
        "unknown outcome must not be retry-safe"
    );
}

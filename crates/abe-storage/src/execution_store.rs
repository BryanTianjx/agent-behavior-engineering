//! Execution attempt journal: durable persistence of Durable Execution attempts.
//!
//! It mirrors the local SQLite form of `abe-storage` (ABE-ADR-003) used by the
//! execution trace store: the table stores the state that the Durable Execution
//! Contract produced, without reinterpreting the contract semantics — those remain
//! the responsibility of `abe-conformance`.
//!
//! # Ordering contract
//!
//! The single source of truth for crash windows (Issue #114 / ABE-REV-019) is
//!
//! **persist intent and COMMIT → dispatch the side effect → persist result and COMMIT**
//!
//! The dispatch window is opened by [`ExecutionStore::mark_dispatch_started`],
//! which clears `effect_confirmed`. Recovery can therefore tell the two crash
//! windows apart:
//!
//! - intent persisted, dispatch window still closed (`effect_confirmed = 0`): the
//!   side effect was **never** dispatched, a retry with the same idempotency key is
//!   safe;
//! - intent persisted, dispatch window open (`effect_confirmed = NULL`): the side
//!   effect **may** have been applied, the attempt needs external reconciliation
//!   and must not be redispatched.
//!
//! # Idempotence
//!
//! `idempotency_key` carries a UNIQUE constraint: a second dispatch with the same
//! key is rejected ([`DurableError::DuplicateIdempotencyKey`]) instead of creating a
//! second record. A *retry* reuses the key of the original dispatch, so it updates
//! the existing record in place.

use std::path::Path;

use abe_conformance::durable_execution::{
    AttemptJournal, DurableError, OutcomeState, PersistedAttempt,
};
use rusqlite::{params, Connection, OptionalExtension};

/// Durable journal of execution attempts (SQLite).
pub struct ExecutionStore {
    conn: Connection,
}

impl ExecutionStore {
    /// Open or create an execution store.
    pub fn open(path: &Path) -> Result<Self, DurableError> {
        let conn = Connection::open(path)
            .map_err(|e| DurableError::Storage(format!("cannot open execution store: {e}")))?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    /// In-memory execution store (for tests / temporary sessions).
    pub fn in_memory() -> Result<Self, DurableError> {
        let conn = Connection::open_in_memory().map_err(|e| {
            DurableError::Storage(format!("cannot open in-memory execution store: {e}"))
        })?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<(), DurableError> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS execution_attempts (
                     execution_id TEXT NOT NULL,
                     attempt_id TEXT NOT NULL,
                     idempotency_key TEXT NOT NULL UNIQUE,
                     state TEXT NOT NULL,
                     contract_id TEXT NOT NULL,
                     intent_json TEXT,
                     result_json TEXT,
                     effect_confirmed INTEGER,
                     updated_at INTEGER NOT NULL,
                     retry_count INTEGER NOT NULL DEFAULT 0,
                     PRIMARY KEY (execution_id, attempt_id)
                 );
                 CREATE INDEX IF NOT EXISTS execution_attempts_by_execution
                     ON execution_attempts (execution_id);",
            )
            .map_err(|e| DurableError::Storage(format!("execution store migration failed: {e}")))
    }

    /// Persist the intent of a new dispatch and commit.
    ///
    /// A key that was already consumed is rejected: the UNIQUE constraint on
    /// `idempotency_key` is the last line of defence against a duplicate dispatch.
    pub fn persist_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
        let inserted = self
            .conn
            .execute(
                "INSERT INTO execution_attempts
                     (execution_id, attempt_id, idempotency_key, state, contract_id,
                      intent_json, result_json, effect_confirmed, updated_at, retry_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT (execution_id, attempt_id) DO NOTHING",
                params![
                    attempt.execution_id,
                    attempt.attempt_id,
                    attempt.idempotency_key,
                    attempt.state.as_str(),
                    attempt.contract_id,
                    attempt.intent_json,
                    attempt.result_json,
                    attempt.effect_confirmed.map(i64::from),
                    to_i64(attempt.updated_at)?,
                    i64::from(attempt.retry_count),
                ],
            )
            .map_err(|e| match is_unique_violation(&e) {
                true => DurableError::DuplicateIdempotencyKey(attempt.idempotency_key.clone()),
                false => DurableError::Storage(format!("execution store insert failed: {e}")),
            })?;
        if inserted == 0 {
            // The (execution_id, attempt_id) pair already exists.
            return Err(DurableError::Storage(format!(
                "attempt `{}` of execution `{}` already exists",
                attempt.attempt_id, attempt.execution_id
            )));
        }
        Ok(())
    }

    /// Persist the intent of a retry and commit.
    ///
    /// A retry reuses the idempotency key of the original dispatch, so the existing
    /// record is updated in place instead of creating a second dispatch.
    pub fn persist_retry_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
        self.conn
            .execute(
                "INSERT INTO execution_attempts
                     (execution_id, attempt_id, idempotency_key, state, contract_id,
                      intent_json, result_json, effect_confirmed, updated_at, retry_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT (idempotency_key) DO UPDATE SET
                     attempt_id = excluded.attempt_id,
                     state = excluded.state,
                     intent_json = excluded.intent_json,
                     result_json = NULL,
                     effect_confirmed = excluded.effect_confirmed,
                     updated_at = excluded.updated_at,
                     retry_count = excluded.retry_count",
                params![
                    attempt.execution_id,
                    attempt.attempt_id,
                    attempt.idempotency_key,
                    attempt.state.as_str(),
                    attempt.contract_id,
                    attempt.intent_json,
                    attempt.result_json,
                    attempt.effect_confirmed.map(i64::from),
                    to_i64(attempt.updated_at)?,
                    i64::from(attempt.retry_count),
                ],
            )
            .map_err(|e| {
                DurableError::Storage(format!("execution store retry intent failed: {e}"))
            })?;
        Ok(())
    }

    /// Open the dispatch window: the side effect may now be applied.
    pub fn mark_dispatch_started(
        &self,
        execution_id: &str,
        attempt_id: &str,
    ) -> Result<(), DurableError> {
        let changed = self
            .conn
            .execute(
                "UPDATE execution_attempts
                 SET effect_confirmed = NULL, updated_at = ?3
                 WHERE execution_id = ?1 AND attempt_id = ?2",
                params![execution_id, attempt_id, now_epoch()?],
            )
            .map_err(|e| {
                DurableError::Storage(format!("execution store dispatch marker failed: {e}"))
            })?;
        if changed == 0 {
            return Err(DurableError::Storage(format!(
                "attempt `{attempt_id}` of execution `{execution_id}` is not persisted"
            )));
        }
        Ok(())
    }

    /// Persist the result of a dispatch and commit.
    pub fn persist_result(
        &self,
        execution_id: &str,
        attempt_id: &str,
        state: OutcomeState,
        effect_confirmed: Option<bool>,
        result_json: Option<&str>,
    ) -> Result<(), DurableError> {
        let changed = self
            .conn
            .execute(
                "UPDATE execution_attempts
                 SET state = ?3, effect_confirmed = ?4, result_json = ?5, updated_at = ?6
                 WHERE execution_id = ?1 AND attempt_id = ?2",
                params![
                    execution_id,
                    attempt_id,
                    state.as_str(),
                    effect_confirmed.map(i64::from),
                    result_json,
                    now_epoch()?
                ],
            )
            .map_err(|e| {
                DurableError::Storage(format!("execution store result write failed: {e}"))
            })?;
        if changed == 0 {
            return Err(DurableError::Storage(format!(
                "attempt `{attempt_id}` of execution `{execution_id}` is not persisted"
            )));
        }
        Ok(())
    }

    /// Load the persisted attempts of one execution instance.
    pub fn load_attempts(&self, execution_id: &str) -> Result<Vec<PersistedAttempt>, DurableError> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT execution_id, attempt_id, idempotency_key, state, contract_id,
                        intent_json, result_json, effect_confirmed, updated_at, retry_count
                 FROM execution_attempts
                 WHERE execution_id = ?1
                 ORDER BY updated_at, attempt_id",
            )
            .map_err(|e| DurableError::Storage(format!("execution store prepare failed: {e}")))?;
        let rows = statement
            .query_map(params![execution_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                ))
            })
            .map_err(|e| DurableError::Storage(format!("execution store query failed: {e}")))?;
        let mut attempts = Vec::new();
        for row in rows {
            let row =
                row.map_err(|e| DurableError::Storage(format!("execution store row failed: {e}")))?;
            attempts.push(row_to_attempt(row)?);
        }
        Ok(attempts)
    }

    /// Load every persisted attempt.
    pub fn load_all_attempts(&self) -> Result<Vec<PersistedAttempt>, DurableError> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT execution_id, attempt_id, idempotency_key, state, contract_id,
                        intent_json, result_json, effect_confirmed, updated_at, retry_count
                 FROM execution_attempts
                 ORDER BY execution_id, updated_at, attempt_id",
            )
            .map_err(|e| DurableError::Storage(format!("execution store prepare failed: {e}")))?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                ))
            })
            .map_err(|e| DurableError::Storage(format!("execution store query failed: {e}")))?;
        let mut attempts = Vec::new();
        for row in rows {
            let row =
                row.map_err(|e| DurableError::Storage(format!("execution store row failed: {e}")))?;
            attempts.push(row_to_attempt(row)?);
        }
        Ok(attempts)
    }

    /// Look up one attempt by its idempotency key.
    pub fn find_by_key(
        &self,
        idempotency_key: &str,
    ) -> Result<Option<PersistedAttempt>, DurableError> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT execution_id, attempt_id, idempotency_key, state, contract_id,
                        intent_json, result_json, effect_confirmed, updated_at, retry_count
                 FROM execution_attempts
                 WHERE idempotency_key = ?1",
            )
            .map_err(|e| DurableError::Storage(format!("execution store prepare failed: {e}")))?;
        let row = statement
            .query_row(params![idempotency_key], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                ))
            })
            .optional()
            .map_err(|e| DurableError::Storage(format!("execution store query failed: {e}")))?;
        match row {
            Some(row) => Ok(Some(row_to_attempt(row)?)),
            None => Ok(None),
        }
    }

    /// Number of persisted attempts.
    pub fn attempt_count(&self) -> Result<usize, DurableError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM execution_attempts", [], |row| {
                row.get(0)
            })
            .map_err(|e| DurableError::Storage(format!("execution store count failed: {e}")))?;
        Ok(usize::try_from(count).unwrap_or(0))
    }
}

impl AttemptJournal for ExecutionStore {
    fn load_all_attempts(&self) -> Result<Vec<PersistedAttempt>, DurableError> {
        ExecutionStore::load_all_attempts(self)
    }

    fn load_attempts(&self, execution_id: &str) -> Result<Vec<PersistedAttempt>, DurableError> {
        ExecutionStore::load_attempts(self, execution_id)
    }

    fn persist_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
        ExecutionStore::persist_intent(self, attempt)
    }

    fn persist_retry_intent(&self, attempt: &PersistedAttempt) -> Result<(), DurableError> {
        ExecutionStore::persist_retry_intent(self, attempt)
    }

    fn mark_dispatch_started(
        &self,
        execution_id: &str,
        attempt_id: &str,
    ) -> Result<(), DurableError> {
        ExecutionStore::mark_dispatch_started(self, execution_id, attempt_id)
    }

    fn persist_result(
        &self,
        execution_id: &str,
        attempt_id: &str,
        state: OutcomeState,
        effect_confirmed: Option<bool>,
        result_json: Option<&str>,
    ) -> Result<(), DurableError> {
        ExecutionStore::persist_result(
            self,
            execution_id,
            attempt_id,
            state,
            effect_confirmed,
            result_json,
        )
    }
}

type AttemptRow = (
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<i64>,
    i64,
    i64,
);

fn row_to_attempt(row: AttemptRow) -> Result<PersistedAttempt, DurableError> {
    let state = OutcomeState::parse(&row.3).ok_or_else(|| {
        DurableError::Storage(format!("unknown persisted outcome state `{}`", row.3))
    })?;
    Ok(PersistedAttempt {
        execution_id: row.0,
        attempt_id: row.1,
        idempotency_key: row.2,
        state,
        contract_id: row.4,
        intent_json: row.5,
        result_json: row.6,
        effect_confirmed: row.7.map(|value| value != 0),
        updated_at: u64::try_from(row.8)
            .map_err(|_| DurableError::Storage("stored updated_at out of range".to_string()))?,
        retry_count: u32::try_from(row.9)
            .map_err(|_| DurableError::Storage("stored retry_count out of range".to_string()))?,
    })
}

fn to_i64(value: u64) -> Result<i64, DurableError> {
    i64::try_from(value)
        .map_err(|_| DurableError::Storage("timestamp out of range for SQLite INTEGER".to_string()))
}

fn now_epoch() -> Result<i64, DurableError> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| {
            DurableError::Storage("the system clock is before the UNIX epoch".to_string())
        })?;
    to_i64(seconds)
}

fn is_unique_violation(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error {
                code: rusqlite::ffi::ErrorCode::ConstraintViolation,
                ..
            },
            _
        )
    )
}

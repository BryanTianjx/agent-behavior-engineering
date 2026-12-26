//! Execution Trace Store: event-level persistence of execution traces (ABE-VIS-001 §3.3).
//!
//! It reuses the existing local SQLite index form of `abe-storage` (ABE-ADR-003):
//! the event table stores only [`CollectedEvent`] values already produced by the Runtime, without reinterpreting event semantics;
//! domain judgments remain the responsibility of `abe-conformance`.
//!
//! Idempotence: the primary key is `(execution_id, event_id)`. Appending the same event twice does not create a second row,
//! consistent with the `ABE-CONF-012` rule of idempotently ignoring duplicate identifiers. Loading restores collection order by `arrival_seq`,
//! so the "occurrence time" and "collection time" fields round-trip unchanged.

use std::path::Path;

use rusqlite::{params, Connection};

use abe_conformance::CollectedEvent;
use abe_core::{Error, Result};

use crate::sqlite_index::{open_confined_connection, SqliteOpenMode};

/// Execution trace event store (SQLite).
pub struct TraceStore {
    conn: Connection,
    /// Keeps the directory handle of the database alive for the lifetime of
    /// the connection (see [`crate::sqlite_index::open_confined_connection`]).
    _handle: Option<std::fs::File>,
    /// How the database was opened.
    mode: SqliteOpenMode,
}

impl TraceStore {
    /// Open or create a trace store.
    ///
    /// The database is created inside the directory that holds it, and the
    /// way it was opened is recorded — see [`TraceStore::open_mode`].
    pub fn open(path: &Path) -> Result<Self> {
        let opened = open_confined_connection(path, "trace store")?;
        let store = Self {
            conn: opened.conn,
            _handle: opened.handle,
            mode: opened.mode,
        };
        store.migrate()?;
        Ok(store)
    }

    /// In-memory trace store (for tests / temporary sessions).
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|e| Error::Other(format!("cannot open in-memory trace store: {e}")))?;
        let store = Self {
            conn,
            _handle: None,
            mode: SqliteOpenMode::InMemory,
        };
        store.migrate()?;
        Ok(store)
    }

    /// How the database was opened.
    ///
    /// [`SqliteOpenMode::AmbientPath`] means the platform offers no
    /// handle-derived path and the database was opened by its ambient path —
    /// the known limitation
    /// [`crate::sqlite_index::KNOWN_LIMITATION_AMBIENT_SQLITE_OPEN`].
    pub fn open_mode(&self) -> SqliteOpenMode {
        self.mode
    }

    fn migrate(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS execution_trace_events (
                     execution_id TEXT NOT NULL,
                     event_id TEXT NOT NULL,
                     arrival_seq INTEGER NOT NULL,
                     occurred_at TEXT NOT NULL,
                     collected_at TEXT NOT NULL,
                     event_json TEXT NOT NULL,
                     PRIMARY KEY (execution_id, event_id)
                 );
                 CREATE INDEX IF NOT EXISTS execution_trace_arrival
                     ON execution_trace_events (execution_id, arrival_seq);",
            )
            .map_err(|e| Error::Other(format!("trace store migration failed: {e}")))
    }

    /// Append events; return the number of rows actually inserted (duplicate events are ignored idempotently).
    ///
    /// **Atomicity**: the whole batch is written in one transaction. If any row fails (`arrival_seq` cannot be
    /// represented as a SQLite INTEGER, event serialization fails, or SQLite errors), the entire batch is rolled back,
    /// leaving no partial rows -- a half trace would be misread as a complete collection during replay (QA-003).
    /// After a failure the connection remains usable and the caller can retry the whole batch.
    pub fn append(&self, events: &[CollectedEvent]) -> Result<usize> {
        // `unchecked_transaction` only needs `&self`: a batch write either fully succeeds or fully fails,
        // so there is no need for an API that exclusively borrows `&mut self`, nor for relaxed concurrency semantics.
        let transaction = self
            .conn
            .unchecked_transaction()
            .map_err(|e| Error::Other(format!("trace store transaction failed: {e}")))?;
        let mut inserted = 0usize;
        for event in events {
            let execution_id = event.event.execution_id.as_str();
            let event_id = event.event.event_id.as_str();
            let payload = serde_json::to_string(&event.event)
                .map_err(|e| Error::Serialization(e.to_string()))?;
            let changed = transaction
                .execute(
                    "INSERT INTO execution_trace_events
                         (execution_id, event_id, arrival_seq, occurred_at, collected_at, event_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (execution_id, event_id) DO NOTHING",
                    params![
                        execution_id,
                        event_id,
                        i64::try_from(event.arrival_seq)
                            .map_err(|_| Error::Other("arrival_seq out of range".to_string()))?,
                        event.event.observed_at,
                        event.collected_at,
                        payload
                    ],
                )
                .map_err(|e| Error::Other(format!("trace store append failed: {e}")))?;
            inserted += changed;
        }
        transaction
            .commit()
            .map_err(|e| Error::Other(format!("trace store commit failed: {e}")))?;
        Ok(inserted)
    }

    /// Load all events for an execution (ordered by collection arrival sequence).
    pub fn load(&self, execution_id: &str) -> Result<Vec<CollectedEvent>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT event_json, collected_at, arrival_seq
                 FROM execution_trace_events
                 WHERE execution_id = ?1
                 ORDER BY arrival_seq",
            )
            .map_err(|e| Error::Other(format!("trace store prepare failed: {e}")))?;
        let rows = statement
            .query_map(params![execution_id], |row| {
                let payload: String = row.get(0)?;
                let collected_at: String = row.get(1)?;
                let arrival_seq: i64 = row.get(2)?;
                Ok((payload, collected_at, arrival_seq))
            })
            .map_err(|e| Error::Other(format!("trace store query failed: {e}")))?;

        let mut events = Vec::new();
        for row in rows {
            let (payload, collected_at, arrival_seq) =
                row.map_err(|e| Error::Other(format!("trace store row failed: {e}")))?;
            let event = serde_json::from_str(&payload)
                .map_err(|e| Error::Serialization(format!("invalid stored event: {e}")))?;
            events.push(CollectedEvent {
                event,
                collected_at,
                arrival_seq: u64::try_from(arrival_seq)
                    .map_err(|_| Error::Other("stored arrival_seq out of range".to_string()))?,
            });
        }
        Ok(events)
    }

    /// Registered execution identifiers (sorted).
    pub fn executions(&self) -> Result<Vec<String>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT DISTINCT execution_id FROM execution_trace_events ORDER BY execution_id",
            )
            .map_err(|e| Error::Other(format!("trace store prepare failed: {e}")))?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| Error::Other(format!("trace store query failed: {e}")))?;
        let mut executions = Vec::new();
        for row in rows {
            executions.push(row.map_err(|e| Error::Other(format!("trace store row failed: {e}")))?);
        }
        Ok(executions)
    }

    /// Number of stored events for an execution.
    pub fn count(&self, execution_id: &str) -> Result<usize> {
        let count: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM execution_trace_events WHERE execution_id = ?1",
                params![execution_id],
                |row| row.get(0),
            )
            .map_err(|e| Error::Other(format!("trace store count failed: {e}")))?;
        Ok(usize::try_from(count).unwrap_or(0))
    }
}

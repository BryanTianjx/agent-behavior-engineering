//! `abe-storage` — file / SQLite storage interfaces and implementations.
//!
//! Constraint (ABE-ENG-001 §5): this crate does **not** define domain semantics;
//! it only persists project packages, artifacts, and reports to files or a local SQLite index.
//!
//! Storage strategy (ABE-ADR-003): **file packages first**, with SQLite as a local index / state store;
//! PostgreSQL will be reconsidered for multi-person collaboration.

#![forbid(unsafe_code)]

pub mod confined;
pub mod execution_store;
pub mod file_store;
pub mod sqlite_index;
pub mod trace_store;

pub use confined::ConfinedResolver;
pub use execution_store::ExecutionStore;
pub use file_store::{FileStore, StoredProject};
pub use sqlite_index::{IndexRow, SqliteIndex};
pub use trace_store::TraceStore;

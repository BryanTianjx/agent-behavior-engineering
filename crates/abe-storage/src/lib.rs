//! `abe-storage` — 文件 / SQLite 存储接口与实现。
//!
//! 约束（ABE-ENG-001 §5）：本 crate **不**定义领域语义；
//! 它只负责把项目包、产物与报告落到文件或本地 SQLite 索引。
//!
//! 存储策略（ABE-ADR-003）：**文件包优先**，SQLite 作为本地索引 / 状态存储；
//! 多人协作再评估 PostgreSQL。

#![forbid(unsafe_code)]

pub mod file_store;
pub mod sqlite_index;
pub mod trace_store;

pub use file_store::{FileStore, StoredProject};
pub use sqlite_index::{IndexRow, SqliteIndex};
pub use trace_store::TraceStore;

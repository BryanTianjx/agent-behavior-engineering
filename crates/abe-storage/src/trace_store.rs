//! Execution Trace Store：执行轨迹的事件级持久化（ABE-VIS-001 §3.3）。
//!
//! 复用 `abe-storage` 既有的本地 SQLite 索引形态（ABE-ADR-003）：
//! 事件表只存 Runtime 已产生的 [`CollectedEvent`]，不重新解释事件语义；
//! 领域判定仍属 `abe-conformance`。
//!
//! 幂等：主键 `(execution_id, event_id)`。重复追加同一事件不会生成第二行，
//! 与 `ABE-CONF-012` 的「重复标识幂等忽略」规则一致。载入按 `arrival_seq`
//! 还原采集顺序，因此「发生时间」与「采集时间」两个字段原样往返。

use std::path::Path;

use rusqlite::{params, Connection};

use abe_conformance::CollectedEvent;
use abe_core::{Error, Result};

/// 执行轨迹事件存储（SQLite）。
pub struct TraceStore {
    conn: Connection,
}

impl TraceStore {
    /// 打开或创建轨迹存储。
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .map_err(|e| Error::Other(format!("cannot open trace store: {e}")))?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    /// 内存轨迹存储（测试 / 临时会话）。
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|e| Error::Other(format!("cannot open in-memory trace store: {e}")))?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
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

    /// 追加事件；返回实际新增的行数（重复事件被幂等忽略）。
    ///
    /// **原子性**：整批事件在同一个事务内写入。任一行失败（`arrival_seq` 无法
    /// 表示为 SQLite INTEGER、事件序列化失败、SQLite 报错）都会回滚整批，
    /// 不留下部分行 —— 半份轨迹在重放时会被误读成一次完整采集（QA-003）。
    /// 失败后连接仍可继续使用，调用方可整批重试。
    pub fn append(&self, events: &[CollectedEvent]) -> Result<usize> {
        // `unchecked_transaction` 只需要 `&self`：批量写入要么全进，要么全不进，
        // 不需要独占 `&mut self` 的 API 也不放宽并发语义。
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

    /// 载入某次执行的全部事件（按采集到达序号）。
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

    /// 已登记的执行标识（排序后）。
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

    /// 某次执行已存储的事件数。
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

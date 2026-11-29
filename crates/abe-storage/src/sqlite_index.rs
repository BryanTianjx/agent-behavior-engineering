//! SQLite local index.
//!
//! Used only as an **index / state store**, not as a source of behavioral facts (ABE-ADR-003).

use rusqlite::{params, Connection};

use abe_core::{Digest, Error, Result, StableId};

/// Index row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexRow {
    /// Project identifier.
    pub project_id: String,
    /// Artifact identifier.
    pub artifact_id: String,
    /// Artifact type.
    pub artifact_kind: String,
    /// Relative path.
    pub relative_path: String,
    /// Content digest.
    pub digest: String,
}

/// SQLite index.
pub struct SqliteIndex {
    conn: Connection,
}

impl SqliteIndex {
    /// Open or create an index database.
    pub fn open(path: &std::path::Path) -> Result<Self> {
        let conn = Connection::open(path)
            .map_err(|e| Error::Other(format!("cannot open sqlite index: {e}")))?;
        let index = Self { conn };
        index.migrate()?;
        Ok(index)
    }

    /// In-memory index (for tests).
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|e| Error::Other(format!("cannot open in-memory sqlite: {e}")))?;
        let index = Self { conn };
        index.migrate()?;
        Ok(index)
    }

    fn migrate(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS artifact_index (
                     project_id TEXT NOT NULL,
                     artifact_id TEXT NOT NULL,
                     artifact_kind TEXT NOT NULL,
                     relative_path TEXT NOT NULL,
                     digest TEXT NOT NULL,
                     PRIMARY KEY (project_id, artifact_id)
                 );",
            )
            .map_err(|e| Error::Other(format!("sqlite migration failed: {e}")))
    }

    /// Register an artifact.
    pub fn upsert(&self, project_id: &StableId, row: &IndexRow) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO artifact_index (project_id, artifact_id, artifact_kind, relative_path, digest)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(project_id, artifact_id) DO UPDATE SET
                     artifact_kind = excluded.artifact_kind,
                     relative_path = excluded.relative_path,
                     digest = excluded.digest",
                params![
                    project_id.as_str(),
                    row.artifact_id,
                    row.artifact_kind,
                    row.relative_path,
                    row.digest
                ],
            )
            .map(|_| ())
            .map_err(|e| Error::Other(format!("sqlite upsert failed: {e}")))
    }

    /// Query all artifacts under a project.
    pub fn list(&self, project_id: &StableId) -> Result<Vec<IndexRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT project_id, artifact_id, artifact_kind, relative_path, digest
                 FROM artifact_index WHERE project_id = ?1 ORDER BY artifact_id",
            )
            .map_err(|e| Error::Other(format!("sqlite prepare failed: {e}")))?;
        let rows = stmt
            .query_map(params![project_id.as_str()], |row| {
                Ok(IndexRow {
                    project_id: row.get(0)?,
                    artifact_id: row.get(1)?,
                    artifact_kind: row.get(2)?,
                    relative_path: row.get(3)?,
                    digest: row.get(4)?,
                })
            })
            .map_err(|e| Error::Other(format!("sqlite query failed: {e}")))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| Error::Other(format!("sqlite row error: {e}")))?);
        }
        Ok(out)
    }

    /// Compute the combined digest of a project's artifact set.
    pub fn project_digest(&self, project_id: &StableId) -> Result<Digest> {
        let rows = self.list(project_id)?;
        let mut parts: Vec<String> = rows
            .iter()
            .map(|r| format!("{}:{}", r.artifact_id, r.digest))
            .collect();
        parts.sort();
        Ok(Digest::of_str(&parts.join("\n")))
    }
}

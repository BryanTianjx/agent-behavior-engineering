//! SQLite local index.
//!
//! Used only as an **index / state store**, not as a source of behavioral facts (ABE-ADR-003).
//!
//! ## How the database file is opened
//!
//! The directory that holds the database is opened as a **directory handle
//! first**. The database itself is then opened through a path derived from
//! that handle where the platform allows it (Linux: `/proc/self/fd/<fd>`),
//! so the database file is created inside that directory instead of at an
//! ambient path.
//!
//! Where the platform offers no handle-derived path — Windows has no
//! `/proc/self/fd`, and the safe standard library offers no equivalent —
//! the database is opened through the ambient path. That is recorded
//! explicitly as [`SqliteOpenMode::AmbientPath`] and documented as the known
//! limitation [`KNOWN_LIMITATION_AMBIENT_SQLITE_OPEN`]; it is never hidden.

use std::path::Path;

use rusqlite::{params, Connection};

use abe_core::{Digest, Error, Result, StableId};

use crate::confined::ConfinedResolver;

/// Known limitation: the SQLite database was opened through an ambient path.
///
/// The platform offers no way to derive a database path from an open
/// directory handle (Windows has no `/proc/self/fd`), so the database is
/// opened by its ambient path. The limitation is recorded in the open mode
/// instead of being silently accepted.
pub const KNOWN_LIMITATION_AMBIENT_SQLITE_OPEN: &str = "ABE-STOR-005";

/// How a SQLite database was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqliteOpenMode {
    /// The database file does not exist on disk: the database lives in
    /// memory.
    InMemory,
    /// The database was opened through a path derived from an open directory
    /// handle, so the database file is created inside that directory.
    HandleDerived,
    /// The database was opened through the ambient path, because the platform
    /// offers no handle-derived path.
    ///
    /// This is the known limitation [`KNOWN_LIMITATION_AMBIENT_SQLITE_OPEN`].
    AmbientPath,
}

/// A SQLite connection plus the directory handle that keeps its path alive.
pub(crate) struct ConfinedConnection {
    /// The SQLite connection.
    pub conn: Connection,
    /// The handle of the directory that holds the database.
    ///
    /// On Linux the database path is derived from this handle
    /// (`/proc/self/fd/<fd>`). SQLite re-opens the journal/WAL files through
    /// that path when it writes, so the handle must stay open for the
    /// lifetime of the connection.
    pub handle: Option<std::fs::File>,
    /// How the database was opened.
    pub mode: SqliteOpenMode,
}

/// Open the SQLite database at `path`.
///
/// The parent directory of the database is opened as a directory handle
/// first; the database is then opened through a handle-derived path where the
/// platform allows it. See the module documentation for the details and for
/// the recorded limitation on platforms that do not.
pub(crate) fn open_confined_connection(path: &Path, label: &str) -> Result<ConfinedConnection> {
    let parent_path = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    // Only the Linux handle-derived path needs the file name; the other
    // platforms open the ambient path. The value is still computed on every
    // platform so the "no file name" error stays the same everywhere.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    let file_name = path.file_name().ok_or_else(|| {
        Error::Other(format!(
            "cannot open {label}: {} has no file name",
            path.display()
        ))
    })?;

    // The directory that holds the database is opened first, as a handle.
    // A missing directory is an error: the database is not created in a
    // directory the caller did not ask for.
    // The directory handle is opened on every platform — a missing
    // directory is an error everywhere — but only Linux can turn it into a
    // handle-derived path, so on the other platforms it is not read.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    let parent = ConfinedResolver::open_existing_directory(parent_path)
        .map_err(|error| Error::Other(format!("cannot open {label}: {error}")))?;

    #[cfg(target_os = "linux")]
    if let Some((derived, handle)) = handle_derived_path(&parent, file_name) {
        let conn = Connection::open(&derived)
            .map_err(|error| Error::Other(format!("cannot open {label}: {error}")))?;
        return Ok(ConfinedConnection {
            conn,
            handle: Some(handle),
            mode: SqliteOpenMode::HandleDerived,
        });
    }

    // No handle-derived path is available on this platform: fall back to the
    // ambient path and record the limitation.
    let conn = Connection::open(path)
        .map_err(|error| Error::Other(format!("cannot open {label}: {error}")))?;
    Ok(ConfinedConnection {
        conn,
        handle: None,
        mode: SqliteOpenMode::AmbientPath,
    })
}

/// Derive the database path from the open directory handle.
///
/// Linux exposes an open file descriptor as `/proc/self/fd/<fd>`; a path
/// built from it designates the very directory the handle refers to, even if
/// the directory has been renamed since it was opened.
#[cfg(target_os = "linux")]
fn handle_derived_path(
    parent: &cap_std::fs::Dir,
    file_name: &std::ffi::OsStr,
) -> Option<(std::path::PathBuf, std::fs::File)> {
    use std::os::unix::io::AsRawFd;

    // Capability probe: without `/proc/self/fd` there is no handle-derived
    // path, and the ambient open is used instead (recorded as a known
    // limitation).
    if !Path::new("/proc/self/fd").is_dir() {
        return None;
    }
    let handle = parent.try_clone().ok()?.into_std_file();
    let mut derived = std::path::PathBuf::from(format!("/proc/self/fd/{}", handle.as_raw_fd()));
    derived.push(file_name);
    Some((derived, handle))
}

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
    /// Keeps the directory handle of the database alive for the lifetime of
    /// the connection (see [`open_confined_connection`]).
    _handle: Option<std::fs::File>,
    /// How the database was opened.
    mode: SqliteOpenMode,
}

impl SqliteIndex {
    /// Open or create an index database.
    ///
    /// The database is created inside the directory that holds it, and the
    /// way it was opened is recorded — see [`SqliteIndex::open_mode`].
    pub fn open(path: &std::path::Path) -> Result<Self> {
        let opened = open_confined_connection(path, "sqlite index")?;
        let index = Self {
            conn: opened.conn,
            _handle: opened.handle,
            mode: opened.mode,
        };
        index.migrate()?;
        Ok(index)
    }

    /// In-memory index (for tests).
    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|e| Error::Other(format!("cannot open in-memory sqlite: {e}")))?;
        let index = Self {
            conn,
            _handle: None,
            mode: SqliteOpenMode::InMemory,
        };
        index.migrate()?;
        Ok(index)
    }

    /// How the database was opened.
    ///
    /// [`SqliteOpenMode::AmbientPath`] means the platform offers no
    /// handle-derived path and the database was opened by its ambient path —
    /// the known limitation [`KNOWN_LIMITATION_AMBIENT_SQLITE_OPEN`].
    pub fn open_mode(&self) -> SqliteOpenMode {
        self.mode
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

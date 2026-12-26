//! File package storage.
//!
//! Write discipline (audit ABE-014): artifacts and manifests must be **atomically replaced** when persisted to disk.
//! In an assurance system, a "half-written report" is more dangerous than "no report" -- a partial file will be
//! read later as a complete but different piece of evidence. Therefore everything goes through
//! [`ConfinedResolver::atomic_write`]: temporary file in the same directory -> write fully + `sync_all` -> `rename`
//! -> directory flush. Any failure cleans up the temporary file, so the target path holds either the old content or the
//! new content, never an intermediate state.
//!
//! The directory flush that makes the replacement **durable** is performed on Unix only; on Windows the replacement
//! is atomic but not durable across a power loss. See
//! [`crate::confined::DIRECTORY_FLUSH_SUPPORTED`].
//!
//! Path confinement (audit ABE-AUD-002-F08, Issue #22): every operation that touches a project package resolves its
//! target **relative to an opened project-directory handle**, so the resolved path is guaranteed to stay inside the
//! project root. See [`crate::confined`] for the policy and the rationale.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use abe_core::{Digest, Error, Result, StableId};
use abe_project::{ArtifactNode, ProjectManifest, ProjectPackage};

use crate::confined::{physical_project_dir_name, ConfinedResolver};
use crate::sqlite_index::{IndexRow, SqliteIndex};

/// The manifest file name inside a project package.
const MANIFEST_FILE_NAME: &str = "abe.project.yaml";

/// Stored project record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredProject {
    /// manifest.
    pub manifest: ProjectManifest,
    /// Relative path of the project package file.
    pub package_path: String,
    /// Manifest digest.
    pub digest: Digest,
}

/// File package storage.
#[derive(Clone, Debug)]
pub struct FileStore {
    root: PathBuf,
}

impl FileStore {
    /// Construct storage with root directory `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Project directory.
    ///
    /// The logical project identifier is encoded into a platform-safe physical
    /// directory name (see [`crate::confined::physical_project_dir_name`]), so
    /// the same logical project works on Windows where `:` is illegal in NTFS
    /// file names.
    pub fn project_dir(&self, project_id: &str) -> PathBuf {
        self.root.join(physical_project_dir_name(project_id))
    }

    /// The confined path resolver for this store.
    ///
    /// Every project-file operation goes through this resolver, so read,
    /// write, delete, rename and index paths share one confinement policy.
    pub fn resolver(&self) -> ConfinedResolver {
        ConfinedResolver::new(self.root.clone())
    }

    /// Atomic write to an arbitrary path.
    ///
    /// The write is **handle-relative**: the parent directory of the target is
    /// opened as a directory handle, and the temporary file, the rename and
    /// the cleanup all happen *relative to that handle*. The write therefore
    /// cannot escape the opened directory, and the target name must be a
    /// single ordinary component (a traversal or an absolute path is
    /// rejected before anything is written).
    ///
    /// This entry point exists for callers that own the target path
    /// themselves (for example a CLI writing an output file outside any
    /// project package). Operations that touch a project package must use
    /// [`ConfinedResolver::atomic_write`] instead, so that the resolved
    /// target is guaranteed to stay inside the project root.
    ///
    /// 1. Create a temporary file in the same directory as the target (only the same directory guarantees `rename` stays on the same filesystem;
    ///    a cross-device `rename` would degrade to a copy and lose atomicity);
    /// 2. After writing fully, call `sync_all` to flush data to the medium;
    /// 3. `rename` replaces the target (an atomic replacement for an existing file under POSIX);
    /// 4. flush the parent directory so the directory entry change is also persisted.
    ///
    /// Any step failing deletes the temporary file and leaves the target file unchanged.
    ///
    /// **Durability**: step 4 is performed on Unix only — see
    /// `crate::confined::DIRECTORY_FLUSH_SUPPORTED`. On Windows the
    /// replacement is atomic but not durable across a power loss.
    pub fn atomic_write(path: &Path, content: &[u8]) -> Result<()> {
        let parent_path = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .ok_or_else(|| {
                Error::Io(format!(
                    "cannot atomically write {}: the path has no file name",
                    path.display()
                ))
            })?;

        // The target name is a single component: the write is confined to the
        // opened parent directory and cannot address anything else.
        ConfinedResolver::validate_relative_path(&file_name)?;

        let parent = ConfinedResolver::open_directory(parent_path)?;
        atomic_write_in_dir(&parent, file_name.as_str(), content)
            .map_err(|error| Error::Io(format!("cannot write {}: {error}", path.display())))
    }

    /// Write a project package.
    ///
    /// The manifest is written into the project directory through a confined
    /// handle, so the resolved target is guaranteed to stay inside the project
    /// root.
    pub fn save_package(&self, package: &ProjectPackage) -> Result<StoredProject> {
        let project_id = package.manifest.id.as_str();
        let yaml = package
            .manifest
            .to_yaml()
            .map_err(|e| Error::Serialization(e.to_string()))?;
        let digest = Digest::of_str(&yaml);

        let resolver = self.resolver();
        let dir = resolver.create_project(project_id)?;
        ConfinedResolver::atomic_write(&dir, MANIFEST_FILE_NAME, yaml.as_bytes())?;

        Ok(StoredProject {
            manifest: package.manifest.clone(),
            package_path: self
                .project_dir(project_id)
                .join(MANIFEST_FILE_NAME)
                .to_string_lossy()
                .to_string(),
            digest,
        })
    }

    /// Read the project manifest.
    ///
    /// A missing project directory and a missing manifest are reported the
    /// same way ("cannot read ..."), which is the contract the REST layer
    /// relies on to map the failure to `404 Not Found`.
    pub fn load_manifest(&self, project_id: &str) -> Result<ProjectManifest> {
        let manifest_path = self.project_dir(project_id).join(MANIFEST_FILE_NAME);
        let dir = self
            .resolver()
            .open_project(project_id)
            .map_err(|e| Error::Io(format!("cannot read {}: {e}", manifest_path.display())))?;
        let raw = ConfinedResolver::read_to_string(&dir, MANIFEST_FILE_NAME)
            .map_err(|e| Error::Io(format!("cannot read {}: {e}", manifest_path.display())))?;
        ProjectManifest::from_yaml(&raw).map_err(|e| Error::Serialization(e.to_string()))
    }

    /// List stored project identifiers.
    ///
    /// The listing is **handle-relative**: the storage root is opened as a
    /// directory handle, every candidate project directory is opened relative
    /// to that handle, and the manifest is checked inside it. A project
    /// directory that has been replaced by a symlink is therefore not
    /// followed, and the listing cannot be redirected outside the root.
    ///
    /// A store whose root does not exist yet lists no projects; that is not an
    /// error, and nothing is created by the listing.
    pub fn list_projects(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let root = match self.resolver().open_existing_root() {
            Ok(dir) => dir,
            // A root that does not exist yet simply holds no projects.
            Err(_) => return Ok(out),
        };
        let entries = match root.entries() {
            Ok(entries) => entries,
            Err(_) => return Ok(out),
        };
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            // A project directory is a real directory, never a symlink.
            let Ok(project) = crate::confined::open_directory_no_follow(&root, &name) else {
                continue;
            };
            let is_project = project
                .metadata(MANIFEST_FILE_NAME)
                .map(|metadata| metadata.is_file())
                .unwrap_or(false);
            if is_project {
                out.push(name);
            }
        }
        out.sort();
        Ok(out)
    }

    /// Write an artifact file and register it in the artifact graph.
    ///
    /// The artifact path is resolved through the confined resolver, so a
    /// traversal attempt or a symlink escape is refused before anything is
    /// written.
    pub fn write_artifact(
        &self,
        package: &mut ProjectPackage,
        artifact_id: StableId,
        artifact_kind: impl Into<String>,
        relative_path: impl Into<String>,
        content: &str,
        derived_from: Vec<StableId>,
    ) -> Result<ArtifactNode> {
        let relative_path = relative_path.into();
        let project_id = package.manifest.id.as_str();

        // The lexical gate runs first: an invalid path is rejected before any
        // directory is created, so a rejected write has no side effect at all.
        ConfinedResolver::validate_relative_path(&relative_path)?;

        let resolver = self.resolver();
        let dir = resolver.create_project(project_id)?;
        ConfinedResolver::atomic_write(&dir, &relative_path, content.as_bytes())?;

        let node = ArtifactNode {
            artifact_id,
            artifact_kind: artifact_kind.into(),
            relative_path,
            digest: Digest::of_str(content),
            derived_from,
        };
        package.artifact_graph.insert(node.clone());
        Ok(node)
    }

    /// Read an artifact file within a project package, rejecting path-traversal attempts.
    ///
    /// The read is performed through the confined project handle, so the
    /// resolved target is guaranteed to stay inside the project root.
    pub fn read_artifact(&self, project_id: &str, relative_path: &str) -> Result<String> {
        // The lexical gate runs first, so an invalid path is reported as
        // invalid regardless of whether the project directory exists.
        ConfinedResolver::validate_relative_path(relative_path)?;
        let dir = self.resolver().open_project(project_id)?;
        ConfinedResolver::read_to_string(&dir, relative_path)
    }

    /// Remove an artifact file within a project package.
    ///
    /// Removing a symlink removes the link, never the file it points at.
    pub fn remove_artifact(&self, project_id: &str, relative_path: &str) -> Result<()> {
        ConfinedResolver::validate_relative_path(relative_path)?;
        let dir = self.resolver().open_project(project_id)?;
        ConfinedResolver::remove_file(&dir, relative_path)
    }

    /// Rename an artifact file within a project package.
    ///
    /// Both the source and the destination are resolved relative to the same
    /// confined project handle.
    pub fn rename_artifact(
        &self,
        project_id: &str,
        from_relative_path: &str,
        to_relative_path: &str,
    ) -> Result<()> {
        let dir = self.resolver().open_project(project_id)?;
        ConfinedResolver::rename(&dir, from_relative_path, to_relative_path)
    }

    /// Synchronize a project's manifest and artifact graph into the SQLite index.
    ///
    /// The index stores only location and digest metadata (ABE-ADR-003); files remain the source of truth.
    ///
    /// The manifest is read through the confined project handle, so a project
    /// directory that has been replaced by a symlink cannot make the index
    /// record bytes from outside the project root.
    pub fn sync_index(&self, index: &SqliteIndex, package: &ProjectPackage) -> Result<()> {
        let project_id = &package.manifest.id;

        let dir = match self.resolver().open_project(project_id.as_str()) {
            Ok(dir) => dir,
            // A project that has not been written to disk yet has no manifest
            // to index; that is not an error.
            Err(_) => return Ok(()),
        };

        if let Ok(yaml) = ConfinedResolver::read_to_string(&dir, MANIFEST_FILE_NAME) {
            index.upsert(
                project_id,
                &IndexRow {
                    project_id: project_id.as_str().to_string(),
                    artifact_id: "artifact:manifest".to_string(),
                    artifact_kind: "project_manifest".to_string(),
                    relative_path: MANIFEST_FILE_NAME.to_string(),
                    digest: Digest::of_str(&yaml).as_str().to_string(),
                },
            )?;
        }
        for node in package.artifact_graph.nodes.values() {
            index.upsert(
                project_id,
                &IndexRow {
                    project_id: project_id.as_str().to_string(),
                    artifact_id: node.artifact_id.as_str().to_string(),
                    artifact_kind: node.artifact_kind.clone(),
                    relative_path: node.relative_path.clone(),
                    digest: node.digest.as_str().to_string(),
                },
            )?;
        }
        Ok(())
    }
}

/// Atomic write of `content` to `file_name` inside the already-open
/// directory handle `parent`.
///
/// The write discipline (ABE-014) is shared by every backend: a temporary
/// file in the same directory, written fully and `sync_all`-ed, renamed over
/// the target, then the directory is flushed. Any failure removes the
/// temporary file, so the target holds either the old or the new content,
/// never an intermediate state.
///
/// Every operation is relative to `parent`: the temporary file, the rename
/// and the cleanup cannot land outside that directory, and there is no
/// path-resolution step between the decision and the syscall.
pub(crate) fn atomic_write_in_dir(
    parent: &cap_std::fs::Dir,
    file_name: &str,
    content: &[u8],
) -> Result<()> {
    // The temporary name includes the pid + an in-process monotonic counter: concurrent writes to the same target cannot collide.
    let temp_name = format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        next_temp_sequence()
    );

    let write = |name: &str, content: &[u8]| -> std::io::Result<()> {
        let mut file = parent.create(name)?;
        std::io::Write::write_all(&mut file, content)?;
        file.sync_all()?;
        Ok(())
    };
    let rename = |from: &str, to: &str| -> std::io::Result<()> {
        parent
            .rename(from, parent, to)
            .map_err(std::io::Error::other)
    };
    let sync_dir = || -> std::io::Result<()> { flush_directory(parent) };
    let remove = |name: &str| -> std::io::Result<()> {
        parent.remove_file(name).map_err(std::io::Error::other)
    };

    atomic_write_core::<std::io::Error>(
        temp_name.as_str(),
        file_name,
        content,
        write,
        rename,
        sync_dir,
        remove,
    )
    .map_err(|error| Error::Io(format!("cannot write {file_name}: {error}")))
}

/// Flush the directory entry of an atomic rename.
///
/// Unix: `fsync` on the directory handle makes the rename durable — the new
/// directory entry survives a power loss.
///
/// Windows: the platform offers no way to flush a directory handle through
/// the safe standard and `cap-std` APIs (`FlushFileBuffers` needs write
/// access that cannot be requested for a directory handle), so the flush is
/// only attempted and its failure is not fatal. The rename stays atomic, but
/// it is **not** durable across a power loss on Windows — see
/// `crate::confined::DIRECTORY_FLUSH_SUPPORTED`.
fn flush_directory(parent: &cap_std::fs::Dir) -> std::io::Result<()> {
    let handle = parent.try_clone()?;
    let file = handle.into_std_file();
    file.sync_all()
}

/// Shared atomic-write orchestration (ABE-014).
///
/// The write discipline — temporary file in the same directory, write fully
/// and `sync_all`, rename over the target, then a best-effort directory
/// fsync, removing the temporary file on any failure so the target holds
/// either the old or the new content — lives here once. The primitive I/O is
/// supplied by the caller as closures, so the cap-std confined backend keeps
/// its path confinement (and symlink refusal) while sharing this exact
/// ordering and cleanup with the plain `std::fs` entry point.
pub(crate) fn atomic_write_core<E>(
    temp_name: &str,
    final_name: &str,
    content: &[u8],
    mut write: impl FnMut(&str, &[u8]) -> std::result::Result<(), E>,
    mut rename: impl FnMut(&str, &str) -> std::result::Result<(), E>,
    mut sync_dir: impl FnMut() -> std::result::Result<(), E>,
    mut remove: impl FnMut(&str) -> std::result::Result<(), E>,
) -> std::result::Result<(), E> {
    if let Err(error) = write(temp_name, content) {
        let _ = remove(temp_name);
        return Err(error);
    }
    if let Err(error) = rename(temp_name, final_name) {
        let _ = remove(temp_name);
        return Err(error);
    }
    // Directory fsync is best-effort: failure does not change that the content
    // was replaced, so it is not surfaced as an error.
    let _ = sync_dir();
    Ok(())
}

/// In-process temporary file counter: concurrent writes to the same target cannot produce colliding temporary names.
fn next_temp_sequence() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    SEQUENCE.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abe_core::Version;
    use abe_project::{
        ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest, ToolchainVersions,
    };

    #[test]
    fn read_artifact_rejects_path_traversal() {
        let store = FileStore::new(std::env::temp_dir().join("abe-read-artifact-test"));
        let err = store
            .read_artifact("project:demo", "../secret.txt")
            .expect_err("parent directory traversal must be rejected");
        assert!(err.to_string().contains("invalid relative artifact path"));
    }

    #[test]
    fn sync_index_records_manifest_and_artifacts() {
        let root = std::env::temp_dir().join(format!("abe-sync-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = FileStore::new(&root);
        let id = StableId::new("project:sync-test").unwrap();
        let mut package = ProjectPackage {
            manifest: ProjectManifest {
                id: id.clone(),
                name: "Sync Test".to_string(),
                project_version: Version::new(0, 1, 0),
                ir_schema_version: Version::new(0, 1, 0),
                behavior_profile: BehaviorProfileRef {
                    id: "BP-01".to_string(),
                    version: "0.1.0".to_string(),
                },
                artifacts: ArtifactPaths {
                    canonical_ir: "models/canonical-ir.json".to_string(),
                    requirements: "requirements/requirements.yaml".to_string(),
                    msc: None,
                    sdl: None,
                    bpmn: None,
                },
                toolchain: ToolchainVersions {
                    abe_version: "0.1.0".to_string(),
                    backends: Default::default(),
                },
                assurance: AssurancePolicy {
                    required_checks: Vec::new(),
                },
            },
            artifact_graph: Default::default(),
        };
        store
            .write_artifact(
                &mut package,
                StableId::new("artifact:canonical-ir").unwrap(),
                "canonical_ir",
                "models/canonical-ir.json",
                "{\"ok\":true}",
                Vec::new(),
            )
            .unwrap();
        store.save_package(&package).unwrap();

        let index = SqliteIndex::in_memory().unwrap();
        store.sync_index(&index, &package).unwrap();

        let rows = index.list(&id).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            store
                .read_artifact(id.as_str(), "models/canonical-ir.json")
                .unwrap(),
            "{\"ok\":true}"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}

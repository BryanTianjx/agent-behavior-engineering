//! File package storage.
//!
//! Write discipline (audit ABE-014): artifacts and manifests must be **atomically replaced** when persisted to disk.
//! In an assurance system, a "half-written report" is more dangerous than "no report" -- a partial file will be
//! read later as a complete but different piece of evidence. Therefore everything goes through
//! [`FileStore::atomic_write`]: temporary file in the same directory -> write fully + `sync_all` -> `rename`
//! -> directory fsync. Any failure cleans up the temporary file, so the target path holds either the old content or the
//! new content, never an intermediate state.

use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use abe_core::{Digest, Error, Result, StableId};
use abe_project::{ArtifactNode, ProjectManifest, ProjectPackage};

use crate::sqlite_index::{IndexRow, SqliteIndex};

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
    pub fn project_dir(&self, project_id: &str) -> PathBuf {
        self.root.join(project_id)
    }

    /// Atomic write:
    ///
    /// 1. Create a temporary file in the same directory as the target (only the same directory guarantees `rename` stays on the same filesystem;
    ///    a cross-device `rename` would degrade to a copy and lose atomicity);
    /// 2. After writing fully, call `sync_all` to flush data to the medium;
    /// 3. `rename` replaces the target (an atomic replacement for an existing file under POSIX);
    /// 4. fsync the parent directory so the directory entry change is also persisted.
    ///
    /// Any step failing deletes the temporary file and leaves the target file unchanged.
    pub fn atomic_write(path: &Path, content: &[u8]) -> Result<()> {
        let parent = path.parent().ok_or_else(|| {
            Error::Io(format!(
                "cannot atomically write {}: the path has no parent directory",
                path.display()
            ))
        })?;
        std::fs::create_dir_all(parent)
            .map_err(|e| Error::Io(format!("cannot create {}: {e}", parent.display())))?;

        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .ok_or_else(|| {
                Error::Io(format!(
                    "cannot atomically write {}: the path has no file name",
                    path.display()
                ))
            })?;

        // The temporary name includes the pid + an in-process monotonic counter: concurrent writes to the same target cannot collide.
        let temp = parent.join(format!(
            ".{file_name}.tmp-{}-{}",
            std::process::id(),
            next_temp_sequence()
        ));

        let write_result = (|| -> std::io::Result<()> {
            let mut file = std::fs::File::create(&temp)?;
            file.write_all(content)?;
            file.sync_all()?;
            Ok(())
        })();

        if let Err(error) = write_result {
            let _ = std::fs::remove_file(&temp);
            return Err(Error::Io(format!(
                "cannot write {}: {error}",
                temp.display()
            )));
        }

        if let Err(error) = std::fs::rename(&temp, path) {
            let _ = std::fs::remove_file(&temp);
            return Err(Error::Io(format!(
                "cannot replace {}: {error}",
                path.display()
            )));
        }

        // Directory fsync is only available on unix: it guarantees that "directory entry renames" are also persisted.
        // Failure does not change the fact that "content was replaced", so it is not raised as an error.
        #[cfg(unix)]
        {
            if let Ok(dir) = std::fs::File::open(parent) {
                let _ = dir.sync_all();
            }
        }

        Ok(())
    }

    /// Write a project package.
    pub fn save_package(&self, package: &ProjectPackage) -> Result<StoredProject> {
        let dir = self.project_dir(package.manifest.id.as_str());
        let path = dir.join("abe.project.yaml");
        let yaml = package
            .manifest
            .to_yaml()
            .map_err(|e| Error::Serialization(e.to_string()))?;
        let digest = Digest::of_str(&yaml);
        Self::atomic_write(&path, yaml.as_bytes())?;
        Ok(StoredProject {
            manifest: package.manifest.clone(),
            package_path: path.to_string_lossy().to_string(),
            digest,
        })
    }

    /// Read the project manifest.
    pub fn load_manifest(&self, project_id: &str) -> Result<ProjectManifest> {
        let path = self.project_dir(project_id).join("abe.project.yaml");
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| Error::Io(format!("cannot read {}: {e}", path.display())))?;
        ProjectManifest::from_yaml(&raw).map_err(|e| Error::Serialization(e.to_string()))
    }

    /// List stored project identifiers.
    pub fn list_projects(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let entries = match std::fs::read_dir(&self.root) {
            Ok(e) => e,
            Err(_) => return Ok(out),
        };
        for entry in entries.flatten() {
            if entry.path().join("abe.project.yaml").is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    out.push(name.to_string());
                }
            }
        }
        out.sort();
        Ok(out)
    }

    /// Write an artifact file and register it in the artifact graph.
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
        let full = self
            .project_dir(package.manifest.id.as_str())
            .join(&relative_path);
        Self::atomic_write(&full, content.as_bytes())?;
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
    pub fn read_artifact(&self, project_id: &str, relative_path: &str) -> Result<String> {
        let rel = Path::new(relative_path);
        if rel.is_absolute()
            || rel.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(Error::Other(format!(
                "invalid relative artifact path `{relative_path}`: must remain inside project package"
            )));
        }
        let full = self.project_dir(project_id).join(rel);
        std::fs::read_to_string(&full)
            .map_err(|e| Error::Io(format!("cannot read {}: {e}", full.display())))
    }

    /// Synchronize a project's manifest and artifact graph into the SQLite index.
    ///
    /// The index stores only location and digest metadata (ABE-ADR-003); files remain the source of truth.
    pub fn sync_index(&self, index: &SqliteIndex, package: &ProjectPackage) -> Result<()> {
        let project_id = &package.manifest.id;
        let manifest_path = self
            .project_dir(project_id.as_str())
            .join("abe.project.yaml");
        if manifest_path.is_file() {
            let yaml = std::fs::read_to_string(&manifest_path)
                .map_err(|e| Error::Io(format!("cannot read {}: {e}", manifest_path.display())))?;
            index.upsert(
                project_id,
                &IndexRow {
                    project_id: project_id.as_str().to_string(),
                    artifact_id: "artifact:manifest".to_string(),
                    artifact_kind: "project_manifest".to_string(),
                    relative_path: "abe.project.yaml".to_string(),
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

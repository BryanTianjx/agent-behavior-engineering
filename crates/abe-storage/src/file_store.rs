//! 文件包存储。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use abe_core::{Digest, Error, Result, StableId};
use abe_project::{ArtifactNode, ProjectManifest, ProjectPackage};

/// 已存储的项目记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredProject {
    /// manifest。
    pub manifest: ProjectManifest,
    /// 项目包文件相对路径。
    pub package_path: String,
    /// manifest 摘要。
    pub digest: Digest,
}

/// 文件包存储。
#[derive(Clone, Debug)]
pub struct FileStore {
    root: PathBuf,
}

impl FileStore {
    /// 构造存储，根目录为 `root`。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// 根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 项目目录。
    pub fn project_dir(&self, project_id: &str) -> PathBuf {
        self.root.join(project_id)
    }

    /// 写入项目包。
    pub fn save_package(&self, package: &ProjectPackage) -> Result<StoredProject> {
        let dir = self.project_dir(package.manifest.id.as_str());
        std::fs::create_dir_all(&dir)
            .map_err(|e| Error::Io(format!("cannot create {}: {e}", dir.display())))?;
        let path = dir.join("abe.project.yaml");
        let yaml = package
            .manifest
            .to_yaml()
            .map_err(|e| Error::Serialization(e.to_string()))?;
        let digest = Digest::of_str(&yaml);
        std::fs::write(&path, yaml)
            .map_err(|e| Error::Io(format!("cannot write {}: {e}", path.display())))?;
        Ok(StoredProject {
            manifest: package.manifest.clone(),
            package_path: path.to_string_lossy().to_string(),
            digest,
        })
    }

    /// 读取项目 manifest。
    pub fn load_manifest(&self, project_id: &str) -> Result<ProjectManifest> {
        let path = self.project_dir(project_id).join("abe.project.yaml");
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| Error::Io(format!("cannot read {}: {e}", path.display())))?;
        ProjectManifest::from_yaml(&raw).map_err(|e| Error::Serialization(e.to_string()))
    }

    /// 列出已存储项目标识。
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

    /// 写入产物文件并登记到产物图。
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
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| Error::Io(format!("cannot create {}: {e}", parent.display())))?;
        }
        std::fs::write(&full, content)
            .map_err(|e| Error::Io(format!("cannot write {}: {e}", full.display())))?;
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
}

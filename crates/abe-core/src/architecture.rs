//! 架构事实：crate 分层与内部依赖的**机器可读单一来源**。
//!
//! 为什么落在 `abe-core`：架构门禁测试 `crates/abe-core/tests/architecture.rs` 与
//! 依赖视图（`abe_model::visualization`，ABE-VIS-001 §9 Phase 1）必须消费**同一份**
//! 依赖事实，不得各自推导一套。门禁测试位于 `abe-core` 的 `tests/` 下，无法依赖上层
//! 的 `abe-model`；因此这份事实只能落在最低层、且双方都合法依赖的 `abe-core`。
//!
//! 事实来源：只读取 `crates/*/Cargo.toml` 中声明的内部 path 依赖，以及 ABE-ENG-001 §5
//! 冻结的分层表。本模块不做语义推导，也不改变任何 crate 的编译依赖关系。
//!
//! 口径说明：内部依赖的扫描范围与既有架构测试一致——包含 `[dev-dependencies]` 里的
//! path 依赖（例如 `abe-model` → `abe-domain`），因为门禁同样是按这个口径判定的。

use std::path::Path;

use crate::digest::Digest;
use crate::error::{Error, Result};

/// ABE-ENG-001 §5 冻结的 crate 数量。
pub const WORKSPACE_CRATE_COUNT: usize = 22;

/// crate 分层表（层号越小越底层）。
///
/// 依赖只允许指向**同层或更低层**（ABE-ENG-001 §5.1）。
pub const CRATE_LAYERS: &[(&str, u8)] = &[
    ("abe-core", 0),
    ("abe-domain", 1),
    ("abe-diagnostics", 1),
    ("abe-ir", 2),
    ("abe-model", 2),
    ("abe-contract", 2),
    ("abe-evidence", 2),
    ("abe-schema", 3),
    ("abe-validator", 3),
    ("abe-transform", 3),
    ("abe-backend-msc", 4),
    ("abe-backend-sdl", 4),
    ("abe-backend-bpmn", 4),
    ("abe-analysis-petri", 4),
    ("abe-formal-tla", 4),
    ("abe-formal-alloy", 4),
    ("abe-compiler", 5),
    ("abe-conformance", 5),
    ("abe-project", 5),
    ("abe-storage", 6),
    ("abe-api", 7),
    ("abe-cli", 7),
];

/// 领域层（core / domain / diagnostics）与 IR / Model / Contract / Evidence
/// 都**不得**依赖的 crate（ABE-ENG-001 §5.1）。
pub const FORBIDDEN_IN_DOMAIN: &[&str] = &[
    "abe-api",
    "abe-storage",
    "abe-backend-msc",
    "abe-backend-sdl",
    "abe-backend-bpmn",
    "abe-analysis-petri",
    "abe-formal-tla",
    "abe-formal-alloy",
    "abe-compiler",
    "abe-conformance",
    "abe-project",
];

/// 查询 crate 所在层号；不在分层表中的名字返回 `None`。
pub fn layer_of(crate_name: &str) -> Option<u8> {
    CRATE_LAYERS
        .iter()
        .find(|(name, _)| *name == crate_name)
        .map(|(_, layer)| *layer)
}

/// 单个 crate 的架构事实：所在层 + 它声明的内部 path 依赖。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateFacts {
    /// crate 名称（与 `crates/<name>` 目录名一致）。
    pub crate_name: String,
    /// 层号（越小越底层）。
    pub layer: u8,
    /// 内部 path 依赖（按名称排序，便于确定性比较）。
    pub dependencies: Vec<String>,
}

impl CrateFacts {
    /// 是否依赖某个 crate。
    pub fn depends_on(&self, crate_name: &str) -> bool {
        self.dependencies.iter().any(|d| d == crate_name)
    }
}

/// 全工作区的架构事实。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchitectureFacts {
    crates: Vec<CrateFacts>,
}

impl ArchitectureFacts {
    /// 从仓库根目录（含 `crates/` 目录）读取全部 crate 的分层与内部依赖事实。
    pub fn from_repo_root(repo_root: &Path) -> Result<Self> {
        Self::from_crates_dir(&repo_root.join("crates"))
    }

    /// 从 `crates/` 目录读取事实。
    pub fn from_crates_dir(crates_dir: &Path) -> Result<Self> {
        let entries = std::fs::read_dir(crates_dir)
            .map_err(|e| Error::Io(format!("cannot read {}: {e}", crates_dir.display())))?;

        let mut names: Vec<String> = Vec::new();
        for entry in entries {
            let entry =
                entry.map_err(|e| Error::Io(format!("cannot read directory entry: {e}")))?;
            let path = entry.path();
            if !path.join("Cargo.toml").is_file() {
                continue;
            }
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_string())
            else {
                return Err(Error::Other(format!(
                    "crate directory name is not valid UTF-8: {}",
                    path.display()
                )));
            };
            names.push(name);
        }
        names.sort();

        let mut crates = Vec::with_capacity(names.len());
        for name in names {
            let manifest_path = crates_dir.join(&name).join("Cargo.toml");
            let raw = std::fs::read_to_string(&manifest_path)
                .map_err(|e| Error::Io(format!("cannot read {}: {e}", manifest_path.display())))?;
            let layer = layer_of(&name).ok_or_else(|| {
                Error::Other(format!(
                    "crate `{name}` 未在 abe_core::architecture::CRATE_LAYERS 中登记分层"
                ))
            })?;
            let mut dependencies = internal_path_dependencies(&raw);
            for dep in &dependencies {
                if layer_of(dep).is_none() {
                    return Err(Error::Other(format!(
                        "crate `{name}` 依赖了未登记分层的内部 crate `{dep}`"
                    )));
                }
            }
            dependencies.sort();
            dependencies.dedup();
            crates.push(CrateFacts {
                crate_name: name,
                layer,
                dependencies,
            });
        }

        Ok(Self { crates })
    }

    /// 全部 crate 事实（按 crate 名排序）。
    pub fn crates(&self) -> &[CrateFacts] {
        &self.crates
    }

    /// 查询单个 crate 的事实。
    pub fn crate_facts(&self, crate_name: &str) -> Option<&CrateFacts> {
        self.crates.iter().find(|c| c.crate_name == crate_name)
    }

    /// 规范形式：`crate\tlayer\tdep,dep` 逐行，按 crate 名排序。
    ///
    /// 用于计算确定性摘要，也是依赖视图与门禁之间的可比对口径。
    pub fn canonical_form(&self) -> String {
        let mut out = String::new();
        for c in &self.crates {
            out.push_str(&format!(
                "{}\t{}\t{}\n",
                c.crate_name,
                c.layer,
                c.dependencies.join(",")
            ));
        }
        out
    }

    /// 架构事实摘要（派生视图携带，用于回溯核对「视图是否与事实同步」）。
    pub fn digest(&self) -> Digest {
        Digest::of_str(&self.canonical_form())
    }

    /// 向上依赖（依赖了更高层 crate）的事实，按 `(from, to)` 返回。
    ///
    /// 空表示依赖方向合法（ABE-ENG-001 §5.1）。
    pub fn upward_dependencies(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for c in &self.crates {
            for dep in &c.dependencies {
                let dep_layer = self.crate_facts(dep).map(|f| f.layer).unwrap_or(u8::MAX);
                if dep_layer > c.layer {
                    out.push((c.crate_name.clone(), dep.clone()));
                }
            }
        }
        out
    }

    /// 全部内部依赖边 `(from, to)`，按 `from`、`to` 排序。
    pub fn dependency_edges(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for c in &self.crates {
            for dep in &c.dependencies {
                out.push((c.crate_name.clone(), dep.clone()));
            }
        }
        out.sort();
        out
    }

    /// 依赖了 `target` 的 crate 列表。
    pub fn dependents_of(&self, target: &str) -> Vec<String> {
        self.crates
            .iter()
            .filter(|c| c.depends_on(target))
            .map(|c| c.crate_name.clone())
            .collect()
    }
}

/// 从 `Cargo.toml` 文本中提取内部（`abe-*`）path 依赖。
///
/// 与既有架构门禁的判定口径保持一致：逐行扫描 `name = { path = "..." }` 形式，
/// 只承认指向工作区内 crate 的 path 依赖。
fn internal_path_dependencies(manifest: &str) -> Vec<String> {
    let mut deps = Vec::new();
    for line in manifest.lines() {
        let line = line.trim();
        if let Some((name, rest)) = line.split_once('=') {
            let name = name.trim();
            if !name.starts_with("abe-") {
                continue;
            }
            if rest.contains("path =") {
                deps.push(name.to_string());
            }
        }
    }
    deps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_table_covers_frozen_crate_list() {
        assert_eq!(
            CRATE_LAYERS.len(),
            WORKSPACE_CRATE_COUNT,
            "分层表必须覆盖 ABE-ENG-001 §5 冻结的 {WORKSPACE_CRATE_COUNT} 个 crate"
        );
    }

    #[test]
    fn layer_lookup_uses_lowest_layer_for_core() {
        assert_eq!(layer_of("abe-core"), Some(0));
        assert_eq!(layer_of("abe-model"), Some(2));
        assert_eq!(layer_of("abe-cli"), Some(7));
        assert_eq!(layer_of("abe-unknown"), None);
    }

    #[test]
    fn parses_only_internal_path_dependencies() {
        let manifest = "\
[dependencies]
serde = \"1.0\"
abe-core = { path = \"../abe-core\", version = \"0.1.0\" }
abe-ir = \"0.1.0\"

[dev-dependencies]
abe-domain = { path = \"../abe-domain\", version = \"0.1.0\" }
";
        let mut deps = internal_path_dependencies(manifest);
        deps.sort();
        assert_eq!(deps, vec!["abe-core".to_string(), "abe-domain".to_string()]);
    }
}

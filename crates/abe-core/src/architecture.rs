//! Architecture facts: the **machine-readable single source of truth** for crate layering and internal dependencies.
//!
//! Why it lives in `abe-core`: the architecture gate test `crates/abe-core/tests/architecture.rs` and
//! the dependency view (`abe_model::visualization`, ABE-VIS-001 §9 Phase 1) must consume the **same**
//! dependency facts; they must not each derive their own set. The gate test lives under `abe-core`\'s `tests/` and cannot depend on upper
//! layers\' `abe-model`; therefore these facts can only live in `abe-core`, the lowest layer that both parties may legitimately depend on.
//!
//! Source of truth: only read internal path dependencies declared in `crates/*/Cargo.toml` and the
//! layering table frozen by ABE-ENG-001 §5. This module performs no semantic inference and does not alter any crate\'s compilation dependency relationships.
//!
//! Convention note: the scan scope for internal dependencies matches the existing architecture test, including
//! path dependencies in `[dev-dependencies]` (for example `abe-model` -> `abe-domain`), because the gate applies the same convention.

use std::path::Path;

use crate::digest::Digest;
use crate::error::{Error, Result};

/// The number of crates frozen by ABE-ENG-001 §5.
pub const WORKSPACE_CRATE_COUNT: usize = 22;

/// Crate layering table (a smaller layer number means a lower layer).
///
/// Dependencies may only point to the **same or a lower layer** (ABE-ENG-001 §5.1).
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

/// Crates that the domain layer (core / domain / diagnostics) and IR / Model / Contract / Evidence
/// are all **forbidden** from depending on (ABE-ENG-001 §5.1).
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

/// Query a crate\'s layer number; names not in the layering table return `None`.
pub fn layer_of(crate_name: &str) -> Option<u8> {
    CRATE_LAYERS
        .iter()
        .find(|(name, _)| *name == crate_name)
        .map(|(_, layer)| *layer)
}

/// Architecture facts for a single crate: its layer + the internal path dependencies it declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateFacts {
    /// Crate name (matching the `crates/<name>` directory name).
    pub crate_name: String,
    /// Layer number (smaller means lower).
    pub layer: u8,
    /// Internal path dependencies (sorted by name for deterministic comparison).
    pub dependencies: Vec<String>,
}

impl CrateFacts {
    /// Whether it depends on a given crate.
    pub fn depends_on(&self, crate_name: &str) -> bool {
        self.dependencies.iter().any(|d| d == crate_name)
    }
}

/// Architecture facts for the entire workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchitectureFacts {
    crates: Vec<CrateFacts>,
}

impl ArchitectureFacts {
    /// Read the layering and internal dependency facts for all crates from the repository root (which contains the `crates/` directory).
    pub fn from_repo_root(repo_root: &Path) -> Result<Self> {
        Self::from_crates_dir(&repo_root.join("crates"))
    }

    /// Read facts from the `crates/` directory.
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
                    "crate `{name}` has no registered layer in abe_core::architecture::CRATE_LAYERS"
                ))
            })?;
            let mut dependencies = internal_path_dependencies(&raw);
            for dep in &dependencies {
                if layer_of(dep).is_none() {
                    return Err(Error::Other(format!(
                        "crate `{name}` depends on internal crate `{dep}` which has no registered layer"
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

    /// All crate facts (sorted by crate name).
    pub fn crates(&self) -> &[CrateFacts] {
        &self.crates
    }

    /// Query the facts for a single crate.
    pub fn crate_facts(&self, crate_name: &str) -> Option<&CrateFacts> {
        self.crates.iter().find(|c| c.crate_name == crate_name)
    }

    /// Canonical form: `crate\tlayer\tdep,dep` one per line, sorted by crate name.
    ///
    /// Used to compute a deterministic digest and as a comparable convention between the dependency view and the gate.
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

    /// Architecture facts digest (carried by derived views, used to check retroactively whether the view is in sync with the facts).
    pub fn digest(&self) -> Digest {
        Digest::of_str(&self.canonical_form())
    }

    /// Upward dependencies (dependencies on higher-layer crates), returned as `(from, to)`.
    ///
    /// Empty means the dependency direction is legal (ABE-ENG-001 §5.1).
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

    /// All internal dependency edges `(from, to)`, sorted by `from` then `to`.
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

    /// The list of crates that depend on `target`.
    pub fn dependents_of(&self, target: &str) -> Vec<String> {
        self.crates
            .iter()
            .filter(|c| c.depends_on(target))
            .map(|c| c.crate_name.clone())
            .collect()
    }
}

/// Extract internal (`abe-*`) path dependencies from `Cargo.toml` text.
///
/// Consistent with the existing architecture gate\'s convention: scan line by line for the form `name = { path = "..." }`,
/// recognizing only path dependencies that point to crates within the workspace.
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
            "The layering table must cover the {WORKSPACE_CRATE_COUNT} crates frozen by ABE-ENG-001 §5"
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

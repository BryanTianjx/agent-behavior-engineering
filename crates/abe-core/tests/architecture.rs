//! Architecture invariant tests: dependency direction constraints.
//!
//! Per ABE-ENG-001 §5.1:
//! > Module events/interfaces use stable DTOs or Traits; circular dependencies are not allowed.
//! > Dependency direction must be constrained via cargo tree and architecture tests.
//! > Domain/IR must not depend on API, Storage, a concrete Backend, or third-party CLI.
//!
//! Source of truth: `abe_core::architecture` (machine-readable crate layering and internal dependencies).
//! This test and the dependency view (the architecture / dependency views of `abe_model::visualization`)
//! consume the **same** facts, so the view cannot drift from the gate conclusion (ABE-VIS-001 §9 Phase 1).
//!
//! Assertions:
//! 1. The workspace crate count corresponds one-to-one with the layering table;
//! 2. The domain layer (core / domain / diagnostics) does not depend on any higher-layer crate;
//! 3. IR / Model / Contract / Evidence do not depend on API, Storage, Backend, Formal, or Analysis;
//! 4. There are no upward dependencies and no dependency cycles.
//!
//! `every_crate_declares_its_responsibility` reads the `description` from `Cargo.toml` directly,
//! and does not touch dependency facts, so it does not belong in the shared fact layer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use abe_core::architecture::{
    ArchitectureFacts, CrateFacts, CRATE_LAYERS, FORBIDDEN_IN_DOMAIN, WORKSPACE_CRATE_COUNT,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn facts() -> ArchitectureFacts {
    ArchitectureFacts::from_repo_root(&repo_root()).expect("architecture facts are readable")
}

/// Workspace crate list (from `crates/*/Cargo.toml`).
fn all_crates() -> Vec<String> {
    facts()
        .crates()
        .iter()
        .map(|c| c.crate_name.clone())
        .collect()
}

fn internal_dependencies(facts: &ArchitectureFacts, crate_name: &str) -> Vec<String> {
    facts
        .crate_facts(crate_name)
        .unwrap_or_else(|| panic!("crate `{crate_name}` does not appear in the architecture facts"))
        .dependencies
        .clone()
}

#[test]
fn workspace_has_all_22_crates() {
    let crates = all_crates();
    assert_eq!(
        crates.len(),
        WORKSPACE_CRATE_COUNT,
        "ABE-ENG-001 §5 specifies {WORKSPACE_CRATE_COUNT} crates, actual: {crates:?}"
    );
}

#[test]
fn every_crate_is_registered_in_the_layer_table() {
    // The layering table and the workspace must correspond one-to-one: when a new crate has no registered layer, fact construction fails immediately,
    // so the dependency direction rules cannot fail silently.
    let facts = facts();
    let mut table: Vec<&str> = CRATE_LAYERS.iter().map(|(name, _)| *name).collect();
    let mut workspace: Vec<&str> = facts
        .crates()
        .iter()
        .map(|c| c.crate_name.as_str())
        .collect();
    table.sort_unstable();
    workspace.sort_unstable();
    assert_eq!(
        table, workspace,
        "The layering table is inconsistent with the workspace crate list (ABE-ENG-001 §5)"
    );
}

#[test]
fn domain_layer_does_not_depend_on_upper_layers() {
    let facts = facts();
    for name in ["abe-core", "abe-domain", "abe-diagnostics"] {
        for dep in internal_dependencies(&facts, name) {
            assert!(
                !FORBIDDEN_IN_DOMAIN.contains(&dep.as_str()),
                "{name} must not depend on {dep} (ABE-ENG-001 §5.1)"
            );
        }
    }
}

#[test]
fn ir_model_contract_evidence_do_not_depend_on_api_storage_or_backends() {
    let facts = facts();
    for name in ["abe-ir", "abe-model", "abe-contract", "abe-evidence"] {
        for dep in internal_dependencies(&facts, name) {
            assert!(
                !FORBIDDEN_IN_DOMAIN.contains(&dep.as_str()),
                "{name} must not depend on {dep} (ABE-ENG-001 §5.1: Domain/IR must not depend on API, Storage, or a concrete Backend)"
            );
        }
    }
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn dependency_direction_never_points_upward() {
    // Dependencies may only point to the **same or a lower layer**, never to a higher layer.
    //
    // Note: ABE-ENG-001 §5.1 places `abe-ir / abe-model / abe-contract / abe-evidence`
    // in the same layer (L2), so **same-layer dependencies are legal** (for example abe-model -> abe-ir).
    let facts = facts();
    let violations = facts.upward_dependencies();
    assert!(
        violations.is_empty(),
        "Dependency direction violation (no upward dependencies allowed): {violations:?}"
    );

    // Cross-check: confirm the layer numbers are not a constant, otherwise the assertions above would degenerate into tautologies.
    let core = facts.crate_facts("abe-core").expect("abe-core exists");
    let cli = facts.crate_facts("abe-cli").expect("abe-cli exists");
    assert!(
        core.layer < cli.layer,
        "The layering table must preserve the partial order"
    );
    assert!(
        cli.depends_on("abe-model"),
        "abe-cli should depend on abe-model; if the facts change, please update this cross-check accordingly"
    );
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn no_cyclic_dependencies() {
    // Topological sort: if it cannot be completed, a cycle exists
    let facts = facts();
    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in facts.crates() {
        graph.insert(c.crate_name.clone(), c.dependencies.clone());
    }

    let mut in_degree: BTreeMap<String, usize> =
        graph.keys().map(|k| (k.clone(), 0usize)).collect();
    for deps in graph.values() {
        for dep in deps {
            *in_degree.entry(dep.clone()).or_insert(0) += 1;
        }
    }

    let mut queue: Vec<String> = in_degree
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(k, _)| k.clone())
        .collect();
    let mut visited = 0usize;
    while let Some(node) = queue.pop() {
        visited += 1;
        for dep in graph.get(&node).into_iter().flatten() {
            let entry = in_degree.get_mut(dep).expect("dep is a known crate");
            *entry -= 1;
            if *entry == 0 {
                queue.push(dep.clone());
            }
        }
    }

    assert_eq!(
        visited,
        graph.len(),
        "Circular dependency detected; could not topologically sort all crates ({} total)",
        graph.len()
    );
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn every_crate_declares_its_responsibility() {
    // Every crate's Cargo.toml must include a description, so reviewers can check it against the §5 responsibility table
    for name in all_crates() {
        let manifest = repo_root().join("crates").join(&name).join("Cargo.toml");
        let raw = std::fs::read_to_string(&manifest).expect("manifest readable");
        assert!(
            raw.contains("description ="),
            "{name}\'s Cargo.toml is missing a description (ABE-ENG-001 §5 requires traceable responsibilities)"
        );
    }
}

#[test]
fn crate_facts_expose_canonical_form_for_derived_views() {
    // Fact-layer self-check: the dependency view consumes exactly canonical_form / digest,
    // so it must cover every crate\'s layering and all dependency edges.
    let facts = facts();
    let canonical = facts.canonical_form();
    for CrateFacts {
        crate_name,
        layer,
        dependencies,
    } in facts.crates()
    {
        assert!(
            canonical.contains(&format!("{crate_name}\t{layer}\t")),
            "canonical_form is missing the layering row for {crate_name}"
        );
        for dep in dependencies {
            assert!(
                canonical.contains(dep.as_str()),
                "Dependency `{dep}` does not appear in the canonical form of the facts"
            );
        }
    }
    assert!(!facts.digest().as_str().is_empty());
    assert_eq!(
        facts.dependency_edges().len(),
        facts
            .crates()
            .iter()
            .map(|c| c.dependencies.len())
            .sum::<usize>(),
        "Dependency edge facts must be consistent with the per-crate dependency declarations"
    );
}

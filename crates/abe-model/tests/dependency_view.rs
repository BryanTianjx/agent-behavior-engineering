//! Dependency view consistency acceptance (ABE-VIS-001 §9 Phase 1, §14).
//!
//! Acceptance criterion (gate acceptance 4): **rendered dependency edges must agree with the
//! layer verdicts of `crates/abe-core/tests/architecture.rs`**.
//!
//! In implementation both consume the same facts (`abe_core::architecture::ArchitectureFacts`),
//! so this test is an executable proof that "the view does not introduce a separate
//! derivation": it re-expands the render result into `(from, to)` edges, compares them
//! against the facts one by one, and re-applies the gate's layer inequality.

use std::path::{Path, PathBuf};

use abe_core::architecture::{layer_of, ArchitectureFacts, WORKSPACE_CRATE_COUNT};
use abe_model::visualization::dependency::crate_node_id;
use abe_model::{DiagramEdgeRelation, DiagramNodeType, MermaidBackend, ViewKind};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn facts() -> ArchitectureFacts {
    ArchitectureFacts::from_repo_root(&repo_root()).expect("architecture facts are readable")
}

/// `crate:abe-model` → `abe-model`
fn crate_of(node_id: &str) -> String {
    node_id
        .strip_prefix("crate:")
        .unwrap_or_else(|| panic!("crate view node ids must start with `crate:`: {node_id}"))
        .to_string()
}

#[test]
fn dependency_edges_match_architecture_facts_exactly() {
    let facts = facts();
    let backend = MermaidBackend::new();
    let diagram = backend
        .render_architecture_diagram(&facts, ViewKind::Dependency)
        .expect("dependency view renders");

    let mut rendered: Vec<(String, String)> = diagram
        .edges
        .iter()
        .filter(|e| e.relation == DiagramEdgeRelation::DependsOn)
        .map(|e| (crate_of(&e.source), crate_of(&e.target)))
        .collect();
    rendered.sort();

    assert_eq!(
        rendered,
        facts.dependency_edges(),
        "dependency view rendered edges must match the architecture facts exactly"
    );
    assert_eq!(
        diagram.edges.len(),
        facts.dependency_edges().len(),
        "the dependency view must not introduce edges beyond the facts"
    );
}

#[test]
fn rendered_dependencies_obey_the_layer_gate() {
    // Same layer inequality as `crates/abe-core/tests/architecture.rs::dependency_direction_never_points_upward`:
    // a dependency may only point to the same layer or a lower layer.
    let facts = facts();
    let backend = MermaidBackend::new();
    let diagram = backend
        .render_architecture_diagram(&facts, ViewKind::Dependency)
        .expect("dependency view renders");

    for edge in &diagram.edges {
        let from = crate_of(&edge.source);
        let to = crate_of(&edge.target);
        let from_layer = layer_of(&from).expect("crate is registered in the layer table");
        let to_layer = layer_of(&to).expect("crate is registered in the layer table");
        assert!(
            to_layer <= from_layer,
            "view has an upward dependency: {from} (L{from_layer}) → {to} (L{to_layer})"
        );
    }

    // The gate's verdict also holds: there are no upward dependencies
    assert!(facts.upward_dependencies().is_empty());

    // Reverse spot-check: at least one cross-layer dependency must exist, otherwise the inequality above could be vacuously true
    let cross_layer = diagram
        .edges
        .iter()
        .any(|e| layer_of(&crate_of(&e.source)) != layer_of(&crate_of(&e.target)));
    assert!(
        cross_layer,
        "the dependency facts should contain at least one cross-layer edge"
    );
}

#[test]
fn dependency_view_covers_every_workspace_crate() {
    let facts = facts();
    let backend = MermaidBackend::new();
    let diagram = backend
        .render_architecture_diagram(&facts, ViewKind::Dependency)
        .expect("dependency view renders");

    assert_eq!(diagram.nodes.len(), WORKSPACE_CRATE_COUNT);
    let mut rendered: Vec<String> = diagram.nodes.iter().map(|n| crate_of(&n.node_id)).collect();
    rendered.sort();
    let mut expected: Vec<String> = facts
        .crates()
        .iter()
        .map(|c| c.crate_name.clone())
        .collect();
    expected.sort();
    assert_eq!(rendered, expected);

    for node in &diagram.nodes {
        assert_eq!(node.node_type, DiagramNodeType::Crate);
        let expected_layer = layer_of(&crate_of(&node.node_id)).unwrap().to_string();
        assert_eq!(
            node.attribute("layer"),
            Some(expected_layer.as_str()),
            "node {} layer attribute must come from the facts",
            node.node_id
        );
        // Architecture view nodes do not come from the IR: forged IR references are not allowed
        assert!(node.ir_element_ref.is_none());
    }
}

#[test]
fn architecture_view_groups_crates_by_declared_layer() {
    let facts = facts();
    let backend = MermaidBackend::new();
    let diagram = backend
        .render_architecture_diagram(&facts, ViewKind::Architecture)
        .expect("architecture view renders");

    // Each declared layer appears as one subgraph in the diagram
    let expected_groups = {
        let mut unique = facts.crates().iter().map(|c| c.layer).collect::<Vec<_>>();
        unique.sort_unstable();
        unique.dedup();
        unique
    };
    assert_eq!(
        diagram
            .content
            .lines()
            .filter(|l| l.trim_start().starts_with("subgraph layer_"))
            .count(),
        expected_groups.len(),
        "the architecture view's layer group count must match the facts"
    );
    for layer in &expected_groups {
        assert!(
            diagram
                .content
                .contains(&format!("subgraph layer_{layer}[\"L{layer}\"]")),
            "missing L{layer} layer group"
        );
    }

    // Each crate appears exactly once
    for c in facts.crates() {
        let node_id = crate_node_id(&c.crate_name);
        assert_eq!(
            diagram
                .nodes
                .iter()
                .filter(|n| n.node_id == node_id)
                .count(),
            1,
            "crate {} must appear exactly once in the architecture view",
            c.crate_name
        );
    }
}

#[test]
fn facts_derived_views_are_still_declared_as_derived() {
    let facts = facts();
    let backend = MermaidBackend::new();
    for view in [ViewKind::Architecture, ViewKind::Dependency] {
        let diagram = backend
            .render_architecture_diagram(&facts, view)
            .expect("architecture view renders");
        assert!(
            diagram.is_derived_view,
            "{view} must be marked as a derived view"
        );
        assert!(
            !diagram.known_semantic_losses.is_empty(),
            "{view} must declare semantic losses"
        );
        assert_eq!(
            diagram.source_facts_digest,
            Some(facts.digest()),
            "{view} must carry the source facts digest for traceability verification"
        );
        assert!(
            diagram.source_ir_digest.is_none(),
            "{view} does not come from the IR and must not forge source_ir_digest"
        );
    }
}

#[test]
fn ir_derived_views_cannot_be_rendered_from_engineering_facts() {
    // Negative case: the view and its source must correspond strictly, otherwise the derived-view traceability claim is distorted.
    let facts = facts();
    let backend = MermaidBackend::new();
    for view in [ViewKind::State, ViewKind::Sequence] {
        let error = backend
            .render_architecture_diagram(&facts, view)
            .expect_err("IR-derived views cannot be rendered from engineering facts");
        assert_eq!(error.len(), 1);
        assert!(error[0].message.contains("IR-derived view"));
    }
}

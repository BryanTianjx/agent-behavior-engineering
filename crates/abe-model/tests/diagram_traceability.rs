//! Node-level traceability acceptance: graph nodes ⇄ Canonical IR elements (ABE-VIS-001 §9 Phase 1).
//!
//! Acceptance criterion (gate acceptance 3): **every rendered node's `ir_element_ref` must be
//! resolvable in the IR**. This file also verifies reverse lookup (IR element → graph node)
//! and "the same element has the same node_id in different views", and keeps a negative case
//! proving the check is not vacuously true.

use std::path::{Path, PathBuf};

use abe_ir::{CanonicalIrPackage, ElementRef};
use abe_model::{DiagramNode, DiagramNodeType, MermaidBackend, ViewKind};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// Use the repository's bundled example IR (also the Golden Test input) rather than a minimal package assembled in the test.
fn example_ir() -> CanonicalIrPackage {
    let path = repo_root()
        .join("examples")
        .join("tool-agent")
        .join("canonical-ir.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    CanonicalIrPackage::from_json(&raw).expect("example IR parses")
}

fn ir_views() -> Vec<ViewKind> {
    ViewKind::all()
        .into_iter()
        .filter(|v| v.is_ir_derived())
        .collect()
}

#[test]
fn every_rendered_node_resolves_to_a_canonical_ir_element() {
    let ir = example_ir();
    let backend = MermaidBackend::new();
    for view in ir_views() {
        let diagram = backend
            .render_diagram(&ir, view)
            .unwrap_or_else(|d| panic!("{view} renders: {d:?}"));
        assert!(!diagram.nodes.is_empty(), "{view} view rendered no nodes");

        let unresolved = diagram.unresolved_element_refs(&ir);
        assert!(
            unresolved.is_empty(),
            "{view} view has node references that cannot be resolved in the IR: {unresolved:?}"
        );

        let without_ref = diagram.nodes_without_ir_ref();
        assert!(
            without_ref.is_empty(),
            "{view} is an IR-derived view; nodes must carry ir_element_ref: {without_ref:?}"
        );

        // IR references on edges (state transitions / messages) must also be resolvable
        for edge in &diagram.edges {
            if let Some(reference) = &edge.ir_element_ref {
                assert!(
                    ir.contains_element(reference),
                    "{view} view edge {} reference {reference} cannot be resolved in the IR",
                    edge.edge_id
                );
            }
        }
    }
}

#[test]
fn trace_index_resolves_in_both_directions() {
    let ir = example_ir();
    let backend = MermaidBackend::new();
    let diagram = backend
        .render_diagram(&ir, ViewKind::State)
        .expect("state view renders");
    let index = diagram.trace_index();

    // Forward: node → IR element
    for node in &diagram.nodes {
        let reference = index
            .element_of(&node.node_id)
            .unwrap_or_else(|| panic!("node {} is missing IR location", node.node_id));
        assert!(ir.contains_element(&ElementRef::parse(reference)));
        // Reverse: IR element → node, must come back to the same node
        assert!(
            index
                .nodes_of(reference)
                .iter()
                .any(|id| id == &node.node_id),
            "reverse lookup lost node {}",
            node.node_id
        );
    }

    // Reverse coverage: every IR state can be located in the state view
    for state in &ir.states {
        let reference = format!("state:{}", state.state_id);
        assert!(
            !index.nodes_of(&reference).is_empty(),
            "IR state {reference} has no corresponding graph node"
        );
    }
    assert_eq!(index.node_count(), diagram.nodes.len());
    assert_eq!(index.element_count(), ir.states.len());
}

#[test]
fn node_identity_is_stable_across_views_and_renders() {
    let ir = example_ir();
    let backend = MermaidBackend::new();

    let state_view = backend
        .render_diagram(&ir, ViewKind::State)
        .expect("state view renders");
    let flowchart_view = backend
        .render_diagram(&ir, ViewKind::Flowchart)
        .expect("flowchart view renders");

    // The same IR state has the same node_id in the state view and the flowchart view - this is "unified node identity"
    let state_ids: Vec<&str> = state_view
        .nodes
        .iter()
        .filter(|n| n.node_type == DiagramNodeType::State)
        .map(|n| n.node_id.as_str())
        .collect();
    for node_id in &state_ids {
        assert!(
            flowchart_view.node(node_id).is_some(),
            "state node {node_id} is missing in the flowchart view"
        );
    }

    // Re-rendering yields exactly the same result (independent of HashMap iteration order or timestamps)
    let again = backend
        .render_diagram(&ir, ViewKind::State)
        .expect("state view renders twice");
    assert_eq!(state_view.nodes, again.nodes);
    assert_eq!(state_view.content, again.content);
    assert_eq!(state_view.content_digest, again.content_digest);
}

#[test]
fn each_view_covers_its_declared_ir_element_domain() {
    let ir = example_ir();
    let backend = MermaidBackend::new();

    let state_view = backend.render_diagram(&ir, ViewKind::State).unwrap();
    let state_refs: Vec<String> = state_view
        .nodes
        .iter()
        .filter_map(|n| n.ir_element_ref.as_ref().map(|r| r.as_str().to_string()))
        .collect();
    assert_eq!(
        state_refs.len(),
        ir.states.len(),
        "the state view must cover all IR states"
    );

    let activity_view = backend.render_diagram(&ir, ViewKind::Activity).unwrap();
    assert_eq!(
        activity_view.nodes.len(),
        ir.actions.len(),
        "the activity view must cover all IR actions"
    );

    let sequence_view = backend.render_diagram(&ir, ViewKind::Sequence).unwrap();
    assert_eq!(
        sequence_view.nodes.len(),
        ir.actors.len(),
        "the sequence view must cover all IR actors"
    );

    // Transition edges: the state view must fully project the IR transitions
    assert_eq!(
        state_view
            .edges
            .iter()
            .filter(|e| e.relation == abe_model::DiagramEdgeRelation::Transition)
            .count(),
        ir.transitions.len()
    );
}

#[test]
fn unresolvable_reference_is_actually_detected() {
    // Negative case: proves the forward check above is not vacuously true.
    let ir = example_ir();
    let backend = MermaidBackend::new();
    let mut diagram = backend
        .render_diagram(&ir, ViewKind::State)
        .expect("state view renders");
    diagram.nodes.push(DiagramNode::for_ir_element(
        DiagramNodeType::State,
        ElementRef::parse("state:GHOST_STATE"),
        "ghost",
    ));
    assert_eq!(
        diagram.unresolved_element_refs(&ir),
        vec!["state:GHOST_STATE".to_string()]
    );
}

#[test]
fn architecture_views_reject_ir_only_rendering() {
    // Architecture / dependency views are sourced from engineering facts; rendering them from the IR must fail rather than fabricate nodes.
    let ir = example_ir();
    let backend = MermaidBackend::new();
    for view in [ViewKind::Architecture, ViewKind::Dependency] {
        let error = backend
            .render_diagram(&ir, view)
            .expect_err("architecture views cannot be rendered from IR alone");
        assert_eq!(error.len(), 1);
        assert!(error[0].message.contains("architecture facts"));
    }
}

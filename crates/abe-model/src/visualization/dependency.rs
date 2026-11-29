//! Architecture and dependency views: consume the machine-readable dependency facts of `abe_core::architecture`.
//!
//! Design constraints (ABE-VIS-001 §9 Phase 1):
//! - the dependency view **reuses** the same facts as the architecture gate test, without a
//!   separate derivation;
//! - the view does not judge "whether a dependency is legal" - legality is judged by
//!   `crates/abe-core/tests/architecture.rs`; the view only projects;
//! - nodes do not come from the Canonical IR, so `ir_element_ref` is `None`, and location
//!   information is carried by `attributes["crate"]`.

use abe_core::ArchitectureFacts;

use crate::visualization::diagram::{
    DiagramEdge, DiagramEdgeRelation, DiagramNode, DiagramNodeType,
};

/// Stable identifier for a crate node (like IR node ids, independent of render order).
pub fn crate_node_id(crate_name: &str) -> String {
    format!("crate:{crate_name}")
}

/// Architecture facts -> graph nodes.
///
/// Node attributes carry the layer number and dependency / dependent counts, for use by
/// "model node attribute inspection".
pub fn dependency_nodes(facts: &ArchitectureFacts) -> Vec<DiagramNode> {
    facts
        .crates()
        .iter()
        .map(|c| {
            DiagramNode::for_external(
                crate_node_id(&c.crate_name),
                DiagramNodeType::Crate,
                c.crate_name.clone(),
            )
            .with_attribute("crate", c.crate_name.clone())
            .with_attribute("layer", c.layer.to_string())
            .with_attribute("dependency_count", c.dependencies.len().to_string())
            .with_attribute(
                "dependent_count",
                facts.dependents_of(&c.crate_name).len().to_string(),
            )
        })
        .collect()
}

/// Architecture facts -> graph relations (crate → crate dependency edges).
pub fn dependency_edges(facts: &ArchitectureFacts) -> Vec<DiagramEdge> {
    facts
        .dependency_edges()
        .into_iter()
        .map(|(from, to)| {
            DiagramEdge::new(
                crate_node_id(&from),
                crate_node_id(&to),
                DiagramEdgeRelation::DependsOn,
            )
            .with_label(format!(
                "L{}",
                facts.crate_facts(&to).map(|f| f.layer).unwrap_or(0)
            ))
        })
        .collect()
}

/// Group by layer (ascending layer number, crates sorted by name within a layer), for the
/// architecture view to render subgraphs.
///
/// Returns `(layer number, crate node id list)`.
pub fn crates_by_layer(facts: &ArchitectureFacts) -> Vec<(u8, Vec<String>)> {
    let mut layers: std::collections::BTreeMap<u8, Vec<String>> = std::collections::BTreeMap::new();
    for c in facts.crates() {
        layers
            .entry(c.layer)
            .or_default()
            .push(c.crate_name.clone());
    }
    layers
        .into_iter()
        .map(|(layer, mut names)| {
            names.sort();
            (
                layer,
                names
                    .into_iter()
                    .map(|n| crate_node_id(&n))
                    .collect::<Vec<_>>(),
            )
        })
        .collect()
}

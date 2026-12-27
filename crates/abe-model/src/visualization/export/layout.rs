//! Deterministic layered layout: place graph nodes / relations at fixed coordinates.
//!
//! Layout is used only for export (SVG / PNG / PDF), **does not enter** the graph model,
//! and does not affect the Mermaid text. Constraints:
//! - pure function, no randomness, no timestamps: same artifact → same layout → same bytes;
//! - layering uses "BFS starting from nodes with no incoming edges": back-edges on cycles do
//!   not push nodes to infinite depth;
//! - within a row, sort by `node_id` so the order is consistent across machines.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::visualization::diagram::{DiagramArtifact, DiagramEdge, DiagramNode};

/// Node box width.
pub const NODE_WIDTH: f32 = 176.0;
/// Node box height.
pub const NODE_HEIGHT: f32 = 44.0;
/// Horizontal gap between adjacent nodes in a row.
pub const H_GAP: f32 = 28.0;
/// Vertical gap between adjacent rows.
pub const V_GAP: f32 = 44.0;
/// Canvas outer margin.
pub const MARGIN: f32 = 24.0;
/// Title area height.
pub const TITLE_HEIGHT: f32 = 28.0;
/// Conservative width per title character (2x bitmap glyph + letter spacing).
pub const TITLE_CHAR_WIDTH: f32 = 13.0;
/// Maximum number of layout layers (prevents cyclic dependencies from blowing up the canvas).
pub const MAX_DEPTH: usize = 12;

/// A placed node.
#[derive(Clone, Debug)]
pub struct PlacedNode<'a> {
    /// The original node.
    pub node: &'a DiagramNode,
    /// Top-left x.
    pub x: f32,
    /// Top-left y.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl PlacedNode<'_> {
    /// Center point.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Label (truncated to the visible length inside the box).
    pub fn fitted_label(&self) -> String {
        // 5x7 glyphs at 2x scale are 12pt per char; leave 8pt padding
        let max_chars = ((self.width - 12.0) / 6.0) as usize;
        let raw = &self.node.label;
        if raw.chars().count() <= max_chars {
            return raw.clone();
        }
        let kept: String = raw.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{kept}...")
    }
}

/// A placed edge (endpoints already clipped to the node box border).
#[derive(Clone, Debug)]
pub struct PlacedEdge<'a> {
    /// The original edge.
    pub edge: &'a DiagramEdge,
    /// Start x.
    pub x1: f32,
    /// Start y.
    pub y1: f32,
    /// End x.
    pub x2: f32,
    /// End y.
    pub y2: f32,
    /// Label (may be empty).
    pub label: Option<String>,
}

/// A laid-out diagram.
#[derive(Clone, Debug)]
pub struct PlacedDiagram<'a> {
    /// Nodes.
    pub nodes: Vec<PlacedNode<'a>>,
    /// Edges.
    pub edges: Vec<PlacedEdge<'a>>,
    /// Canvas width.
    pub width: f32,
    /// Canvas height.
    pub height: f32,
    /// Title (pure ASCII, for bitmap / PDF export).
    pub title: String,
    /// Export degradation notes (e.g. self-loop edges not exported, non-ASCII labels degraded).
    pub warnings: Vec<String>,
}

/// Compute the layer number of each node.
fn depths(nodes: &[DiagramNode], edges: &[DiagramEdge]) -> BTreeMap<String, usize> {
    let mut adjacency: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut has_incoming: BTreeSet<&str> = BTreeSet::new();
    let known: BTreeSet<&str> = nodes.iter().map(|n| n.node_id.as_str()).collect();

    for edge in edges {
        if edge.source == edge.target {
            continue;
        }
        if !known.contains(edge.source.as_str()) || !known.contains(edge.target.as_str()) {
            continue;
        }
        adjacency
            .entry(edge.source.as_str())
            .or_default()
            .push(edge.target.as_str());
        has_incoming.insert(edge.target.as_str());
    }

    let mut depth: BTreeMap<String, usize> =
        nodes.iter().map(|n| (n.node_id.clone(), 0usize)).collect();
    let mut visited: BTreeSet<&str> = BTreeSet::new();
    let mut queue: VecDeque<(&str, usize)> = VecDeque::new();

    for node in nodes {
        let id = node.node_id.as_str();
        if !has_incoming.contains(id) {
            visited.insert(id);
            queue.push_back((id, 0));
        }
    }
    // When everything is a cycle (no node without incoming edges), start BFS from the lexicographically smallest node for determinism
    if queue.is_empty() {
        if let Some(first) = nodes.iter().map(|n| n.node_id.as_str()).min() {
            visited.insert(first);
            queue.push_back((first, 0));
        }
    }

    while let Some((current, level)) = queue.pop_front() {
        depth.insert(current.to_string(), level.min(MAX_DEPTH));
        for next in adjacency.get(current).into_iter().flatten() {
            if visited.insert(next) {
                queue.push_back((next, level + 1));
            }
        }
    }

    depth
}

/// Compute the intersection of a ray from the center with the rectangle border (to clip an edge to the box border).
fn clip_to_border(center: (f32, f32), size: (f32, f32), direction: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = direction;
    if dx == 0.0 && dy == 0.0 {
        return center;
    }
    let tx = if dx == 0.0 {
        f32::INFINITY
    } else {
        (size.0 / 2.0) / dx.abs()
    };
    let ty = if dy == 0.0 {
        f32::INFINITY
    } else {
        (size.1 / 2.0) / dy.abs()
    };
    let t = tx.min(ty);
    (center.0 + dx * t, center.1 + dy * t)
}

/// Generate a deterministic layout.
pub fn layout(diagram: &DiagramArtifact) -> PlacedDiagram<'_> {
    let mut warnings = Vec::new();
    let depth = depths(&diagram.nodes, &diagram.edges);

    let mut rows: BTreeMap<usize, Vec<&DiagramNode>> = BTreeMap::new();
    for node in &diagram.nodes {
        let level = depth.get(&node.node_id).copied().unwrap_or(0);
        rows.entry(level).or_default().push(node);
    }
    for nodes in rows.values_mut() {
        nodes.sort_by(|a, b| a.node_id.cmp(&b.node_id));
    }

    let row_count = rows.len().max(1);
    let widest_row = rows.values().map(Vec::len).max().unwrap_or(1);
    let content_width =
        widest_row as f32 * NODE_WIDTH + (widest_row.saturating_sub(1)) as f32 * H_GAP;
    let title = format!(
        "{} view (derived, not authoritative) - {} nodes / {} edges",
        diagram.view.as_str(),
        diagram.nodes.len(),
        diagram.edges.len()
    );
    // The title must not be clipped by the canvas: widen the canvas by the conservative width of the 2x bitmap glyphs
    let title_width = title.chars().count() as f32 * TITLE_CHAR_WIDTH + 2.0 * MARGIN;
    let width = content_width.max(title_width) + 2.0 * MARGIN;
    let height = MARGIN
        + TITLE_HEIGHT
        + row_count as f32 * NODE_HEIGHT
        + (row_count.saturating_sub(1)) as f32 * V_GAP
        + MARGIN;

    let mut placed_nodes: Vec<PlacedNode<'_>> = Vec::new();
    let mut positions: BTreeMap<&str, (f32, f32)> = BTreeMap::new();
    for (row_index, (_, nodes)) in rows.iter().enumerate() {
        let row_width =
            nodes.len() as f32 * NODE_WIDTH + (nodes.len().saturating_sub(1)) as f32 * H_GAP;
        let start_x = MARGIN + (width - 2.0 * MARGIN - row_width) / 2.0;
        for (column, node) in nodes.iter().enumerate() {
            let x = start_x + column as f32 * (NODE_WIDTH + H_GAP);
            let y = MARGIN + TITLE_HEIGHT + row_index as f32 * (NODE_HEIGHT + V_GAP);
            positions.insert(node.node_id.as_str(), (x, y));
            placed_nodes.push(PlacedNode {
                node,
                x,
                y,
                width: NODE_WIDTH,
                height: NODE_HEIGHT,
            });
        }
    }

    let mut placed_edges: Vec<PlacedEdge<'_>> = Vec::new();
    for edge in &diagram.edges {
        if edge.source == edge.target {
            warnings.push(format!(
                "self-loop edge `{}` is omitted from exported diagrams",
                edge.edge_id
            ));
            continue;
        }
        let (Some(&(sx, sy)), Some(&(tx, ty))) = (
            positions.get(edge.source.as_str()),
            positions.get(edge.target.as_str()),
        ) else {
            warnings.push(format!(
                "edge `{}` references a node outside the diagram and is omitted",
                edge.edge_id
            ));
            continue;
        };
        let source_center = (sx + NODE_WIDTH / 2.0, sy + NODE_HEIGHT / 2.0);
        let target_center = (tx + NODE_WIDTH / 2.0, ty + NODE_HEIGHT / 2.0);
        let direction = (
            target_center.0 - source_center.0,
            target_center.1 - source_center.1,
        );
        let start = clip_to_border(source_center, (NODE_WIDTH, NODE_HEIGHT), direction);
        let end = clip_to_border(
            target_center,
            (NODE_WIDTH, NODE_HEIGHT),
            (-direction.0, -direction.1),
        );
        placed_edges.push(PlacedEdge {
            edge,
            x1: start.0,
            y1: start.1,
            x2: end.0,
            y2: end.1,
            label: edge.label.clone(),
        });
    }

    let title = format!(
        "{} view (derived, not authoritative) - {} nodes / {} edges",
        diagram.view.as_str(),
        diagram.nodes.len(),
        diagram.edges.len()
    );

    PlacedDiagram {
        nodes: placed_nodes,
        edges: placed_edges,
        width,
        height,
        title,
        warnings,
    }
}

/// Degrade non-ASCII text to ASCII (the built-in bitmap / PDF fonts cover ASCII only).
///
/// Returns the degraded text and whether degradation occurred.
pub fn ascii_degrade(text: &str) -> (String, bool) {
    let mut degraded = false;
    let out: String = text
        .chars()
        .map(|c| {
            if c.is_ascii() {
                c
            } else {
                degraded = true;
                '?'
            }
        })
        .collect();
    (out, degraded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visualization::diagram::{
        DiagramEdge, DiagramEdgeRelation, DiagramNode, DiagramNodeType,
    };
    use crate::visualization::ViewKind;
    use abe_core::{Digest, StableId};

    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn artifact(nodes: Vec<DiagramNode>, edges: Vec<DiagramEdge>) -> DiagramArtifact {
        DiagramArtifact {
            diagram_id: StableId::new("diagram:test:layout").unwrap(),
            view: ViewKind::Flowchart,
            backend_id: "test".to_string(),
            backend_version: "0.1.0".to_string(),
            nodes,
            edges,
            content: String::new(),
            content_digest: Digest::of_str(""),
            source_ir_digest: Some(Digest::of_str("ir")),
            source_facts_digest: None,
            is_derived_view: true,
            is_native_artifact: false,
            schema_version: crate::visualization::diagram::DIAGRAM_ARTIFACT_SCHEMA_VERSION
                .to_string(),
            format: "mermaid".to_string(),
            origin_model: Some("pkg:test@0.1.0".to_string()),
            read_only: true,
            known_semantic_losses: vec!["test".to_string()],
        }
    }

    #[test]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
    fn layout_is_deterministic_and_orders_rows_by_depth() {
        let n = |id: &str| DiagramNode::for_external(id, DiagramNodeType::Crate, id);
        let edges = vec![
            DiagramEdge::new("b", "c", DiagramEdgeRelation::DependsOn),
            DiagramEdge::new("a", "b", DiagramEdgeRelation::DependsOn),
        ];
        let diagram = artifact(vec![n("c"), n("b"), n("a")], edges);

        let first = layout(&diagram);
        let second = layout(&diagram);
        assert_eq!(first.width, second.width);
        assert_eq!(first.height, second.height);
        assert_eq!(first.nodes.len(), 3);
        // a is at layer 0, b at layer 1, c at layer 2
        let y_of = |id: &str| {
            first
                .nodes
                .iter()
                .find(|p| p.node.node_id == id)
                .map(|p| p.y)
                .unwrap()
        };
        assert!(y_of("a") < y_of("b"));
        assert!(y_of("b") < y_of("c"));
    }

    #[test]
    fn cyclic_graphs_still_lay_out() {
        let n = |id: &str| DiagramNode::for_external(id, DiagramNodeType::Crate, id);
        let edges = vec![
            DiagramEdge::new("a", "b", DiagramEdgeRelation::DependsOn),
            DiagramEdge::new("b", "a", DiagramEdgeRelation::DependsOn),
        ];
        let diagram = artifact(vec![n("a"), n("b")], edges);
        let placed = layout(&diagram);
        assert_eq!(placed.nodes.len(), 2);
        assert!(placed.height > 0.0);
    }

    #[test]
    fn self_loops_are_reported_not_drawn() {
        let n = |id: &str| DiagramNode::for_external(id, DiagramNodeType::State, id);
        let edges = vec![DiagramEdge::new("a", "a", DiagramEdgeRelation::Transition)];
        let diagram = artifact(vec![n("a")], edges);
        let placed = layout(&diagram);
        assert!(placed.edges.is_empty());
        assert_eq!(placed.warnings.len(), 1);
        assert!(placed.warnings[0].contains("self-loop"));
    }

    #[test]
    fn ascii_degrade_marks_loss() {
        assert_eq!(ascii_degrade("CREATED"), ("CREATED".to_string(), false));
        let (text, degraded) = ascii_degrade("éé");
        assert_eq!(text, "??");
        assert!(degraded);
    }
}

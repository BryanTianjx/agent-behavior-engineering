//! 确定性分层布局：把图形节点/关系放到固定坐标上。
//!
//! 布局只用于导出（SVG / PNG / PDF），**不进入**图形模型，也不影响 Mermaid 文本。
//! 约束：
//! - 纯函数、无随机数、无时间戳：同一产物 → 同一布局 → 同一字节输出；
//! - 分层用「从无入边节点出发的 BFS」：环上的回边不会把节点推到无穷层；
//! - 行内按 `node_id` 排序，保证不同机器上顺序一致。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::visualization::diagram::{DiagramArtifact, DiagramEdge, DiagramNode};

/// 节点框宽度。
pub const NODE_WIDTH: f32 = 176.0;
/// 节点框高度。
pub const NODE_HEIGHT: f32 = 44.0;
/// 同行相邻节点的水平间隔。
pub const H_GAP: f32 = 28.0;
/// 相邻行的垂直间隔。
pub const V_GAP: f32 = 44.0;
/// 画布外边距。
pub const MARGIN: f32 = 24.0;
/// 标题区高度。
pub const TITLE_HEIGHT: f32 = 28.0;
/// 标题字符的保守宽度（2 倍点阵字形 + 字距）。
pub const TITLE_CHAR_WIDTH: f32 = 13.0;
/// 自动布局的最大层数（防止环形依赖把画布拉爆）。
pub const MAX_DEPTH: usize = 12;

/// 已放置的节点。
#[derive(Clone, Debug)]
pub struct PlacedNode<'a> {
    /// 原始节点。
    pub node: &'a DiagramNode,
    /// 左上角 x。
    pub x: f32,
    /// 左上角 y。
    pub y: f32,
    /// 宽。
    pub width: f32,
    /// 高。
    pub height: f32,
}

impl PlacedNode<'_> {
    /// 中心点。
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// 标签（截断到框内可见长度）。
    pub fn fitted_label(&self) -> String {
        // 5×7 字形在 2 倍缩放下每字符 12pt，留 8pt 内边距
        let max_chars = ((self.width - 12.0) / 6.0) as usize;
        let raw = &self.node.label;
        if raw.chars().count() <= max_chars {
            return raw.clone();
        }
        let kept: String = raw.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{kept}...")
    }
}

/// 已放置的边（端点已裁剪到节点框边界）。
#[derive(Clone, Debug)]
pub struct PlacedEdge<'a> {
    /// 原始边。
    pub edge: &'a DiagramEdge,
    /// 起点 x。
    pub x1: f32,
    /// 起点 y。
    pub y1: f32,
    /// 终点 x。
    pub x2: f32,
    /// 终点 y。
    pub y2: f32,
    /// 标签（可为空）。
    pub label: Option<String>,
}

/// 已布局的图形。
#[derive(Clone, Debug)]
pub struct PlacedDiagram<'a> {
    /// 节点。
    pub nodes: Vec<PlacedNode<'a>>,
    /// 边。
    pub edges: Vec<PlacedEdge<'a>>,
    /// 画布宽。
    pub width: f32,
    /// 画布高。
    pub height: f32,
    /// 标题（纯 ASCII，位图 / PDF 导出用）。
    pub title: String,
    /// 导出降级说明（例如自环边未导出、非 ASCII 标签降级）。
    pub warnings: Vec<String>,
}

/// 计算每个节点的层号。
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
    // 全是环（没有无入边节点）时，从字典序最小的节点起 BFS，保证确定性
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

/// 计算中心点到矩形边界的交点（用于把边裁剪到框边）。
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

/// 生成确定性布局。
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
    // 标题不能被画布裁掉：按 2 倍点阵字形的保守宽度撑开画布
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

/// 把非 ASCII 文本降级为 ASCII（位图 / PDF 内置字体只覆盖 ASCII）。
///
/// 返回降级后的文本，以及是否发生了降级。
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
            known_semantic_losses: vec!["test".to_string()],
        }
    }

    #[test]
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
        // a 在 0 层，b 在 1 层，c 在 2 层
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
        let (text, degraded) = ascii_degrade("状态");
        assert_eq!(text, "??");
        assert!(degraded);
    }
}

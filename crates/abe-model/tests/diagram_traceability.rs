//! 节点级追溯验收：图形节点 ⇄ Canonical IR 元素（ABE-VIS-001 §9 Phase 1）。
//!
//! 验收口径（卡面验收 3）：**每个渲染出的节点，其 `ir_element_ref` 必须在 IR 中可解析**。
//! 本文件同时验证反向定位（IR 元素 → 图形节点）与「同一元素在不同视图中同一 node_id」，
//! 并保留一个负例，证明该判定不是恒真。

use std::path::{Path, PathBuf};

use abe_ir::{CanonicalIrPackage, ElementRef};
use abe_model::{DiagramNode, DiagramNodeType, MermaidBackend, ViewKind};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// 使用仓库自带的示例 IR（同时是 Golden Test 输入），而不是测试内拼装的最小包。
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
        assert!(!diagram.nodes.is_empty(), "{view} 视图没有渲染出任何节点");

        let unresolved = diagram.unresolved_element_refs(&ir);
        assert!(
            unresolved.is_empty(),
            "{view} 视图存在无法在 IR 中解析的节点引用：{unresolved:?}"
        );

        let without_ref = diagram.nodes_without_ir_ref();
        assert!(
            without_ref.is_empty(),
            "{view} 是 IR 派生视图，节点必须携带 ir_element_ref：{without_ref:?}"
        );

        // 边上的 IR 引用（状态转换 / 消息）同样必须可解析
        for edge in &diagram.edges {
            if let Some(reference) = &edge.ir_element_ref {
                assert!(
                    ir.contains_element(reference),
                    "{view} 视图边 {} 的引用 {reference} 在 IR 中无法解析",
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

    // 正向：节点 → IR 元素
    for node in &diagram.nodes {
        let reference = index
            .element_of(&node.node_id)
            .unwrap_or_else(|| panic!("节点 {} 缺少 IR 定位", node.node_id));
        assert!(ir.contains_element(&ElementRef::parse(reference)));
        // 反向：IR 元素 → 节点，必须回到同一个节点
        assert!(
            index
                .nodes_of(reference)
                .iter()
                .any(|id| id == &node.node_id),
            "反向定位丢失节点 {}",
            node.node_id
        );
    }

    // 反向覆盖：IR 中每个状态都能在状态视图里被定位
    for state in &ir.states {
        let reference = format!("state:{}", state.state_id);
        assert!(
            !index.nodes_of(&reference).is_empty(),
            "IR 状态 {reference} 没有对应的图形节点"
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

    // 同一 IR 状态在状态视图与流程视图中 node_id 相同 —— 这就是「统一节点标识」
    let state_ids: Vec<&str> = state_view
        .nodes
        .iter()
        .filter(|n| n.node_type == DiagramNodeType::State)
        .map(|n| n.node_id.as_str())
        .collect();
    for node_id in &state_ids {
        assert!(
            flowchart_view.node(node_id).is_some(),
            "状态节点 {node_id} 在流程视图中丢失"
        );
    }

    // 重复渲染结果完全一致（不依赖 HashMap 迭代顺序或时间戳）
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
        "状态视图必须覆盖全部 IR 状态"
    );

    let activity_view = backend.render_diagram(&ir, ViewKind::Activity).unwrap();
    assert_eq!(
        activity_view.nodes.len(),
        ir.actions.len(),
        "活动视图必须覆盖全部 IR 动作"
    );

    let sequence_view = backend.render_diagram(&ir, ViewKind::Sequence).unwrap();
    assert_eq!(
        sequence_view.nodes.len(),
        ir.actors.len(),
        "时序视图必须覆盖全部 IR 参与者"
    );

    // 转换边：状态视图必须完整投影 IR 转换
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
    // 负例：证明上面的正向检查不是恒真。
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
    // 架构 / 依赖视图的来源是工程事实，用 IR 渲染必须报错而不是凭空生成节点。
    let ir = example_ir();
    let backend = MermaidBackend::new();
    for view in [ViewKind::Architecture, ViewKind::Dependency] {
        let error = backend
            .render_diagram(&ir, view)
            .expect_err("architecture views cannot be rendered from IR alone");
        assert_eq!(error.len(), 1);
        assert!(error[0].message.contains("架构事实"));
    }
}

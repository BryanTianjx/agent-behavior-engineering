//! 依赖视图一致性验收（ABE-VIS-001 §9 Phase 1、§14）。
//!
//! 验收口径（卡面验收 4）：**渲染出的依赖边必须与 `crates/abe-core/tests/architecture.rs`
//! 的层级判定结论一致**。
//!
//! 实现上两者消费同一份事实（`abe_core::architecture::ArchitectureFacts`），
//! 因此本测试是「视图没有另起一套推导」的可执行证明：它把渲染结果重新展开成
//! `(from, to)` 边，与事实逐条比对，并复用门禁的分层不等式重新判定一次。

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
        .unwrap_or_else(|| panic!("crate 视图节点 id 必须以 `crate:` 开头：{node_id}"))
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
        "依赖视图渲染出的边必须与架构事实逐条一致"
    );
    assert_eq!(
        diagram.edges.len(),
        facts.dependency_edges().len(),
        "依赖视图不应引入事实之外的边"
    );
}

#[test]
fn rendered_dependencies_obey_the_layer_gate() {
    // 与 `crates/abe-core/tests/architecture.rs::dependency_direction_never_points_upward`
    // 使用同一分层不等式：依赖只能指向同层或更低层。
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
            "视图出现了向上依赖：{from}（L{from_layer}）→ {to}（L{to_layer}）"
        );
    }

    // 门禁的结论同样成立：没有向上依赖
    assert!(facts.upward_dependencies().is_empty());

    // 反向抽查：至少存在一条跨层依赖，否则上面的不等式可能是恒真
    let cross_layer = diagram
        .edges
        .iter()
        .any(|e| layer_of(&crate_of(&e.source)) != layer_of(&crate_of(&e.target)));
    assert!(cross_layer, "依赖事实应至少包含一条跨层边");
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
            "节点 {} 的层属性必须来自事实",
            node.node_id
        );
        // 架构视图节点不来自 IR：不允许伪造 IR 引用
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

    // 每个声明过的层都在图里出现一次 subgraph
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
        "架构视图的层分组数量必须与事实一致"
    );
    for layer in &expected_groups {
        assert!(
            diagram
                .content
                .contains(&format!("subgraph layer_{layer}[\"L{layer}\"]")),
            "缺少 L{layer} 层分组"
        );
    }

    // 每个 crate 恰好出现一次
    for c in facts.crates() {
        let node_id = crate_node_id(&c.crate_name);
        assert_eq!(
            diagram
                .nodes
                .iter()
                .filter(|n| n.node_id == node_id)
                .count(),
            1,
            "crate {} 在架构视图中必须恰好出现一次",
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
        assert!(diagram.is_derived_view, "{view} 必须标记为派生视图");
        assert!(
            !diagram.known_semantic_losses.is_empty(),
            "{view} 必须声明语义损失"
        );
        assert_eq!(
            diagram.source_facts_digest,
            Some(facts.digest()),
            "{view} 必须携带来源事实摘要，便于回溯核对"
        );
        assert!(
            diagram.source_ir_digest.is_none(),
            "{view} 不来自 IR，不得伪造 source_ir_digest"
        );
    }
}

#[test]
fn ir_derived_views_cannot_be_rendered_from_engineering_facts() {
    // 负例：视图与来源必须严格对应，否则「派生视图」的追溯声明会失真。
    let facts = facts();
    let backend = MermaidBackend::new();
    for view in [ViewKind::State, ViewKind::Sequence] {
        let error = backend
            .render_architecture_diagram(&facts, view)
            .expect_err("IR 派生视图不能用工程事实渲染");
        assert_eq!(error.len(), 1);
        assert!(error[0].message.contains("IR 派生视图"));
    }
}

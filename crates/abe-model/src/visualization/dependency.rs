//! 架构与依赖视图：消费 `abe_core::architecture` 的机器可读依赖事实。
//!
//! 设计约束（ABE-VIS-001 §9 Phase 1）：
//! - 依赖视图**复用**架构门禁测试的同一份事实，不另起一套推导；
//! - 视图不做「依赖是否合法」的判定——合法性由
//!   `crates/abe-core/tests/architecture.rs` 判定，视图只做投影；
//! - 节点不来自 Canonical IR，因此 `ir_element_ref` 为 `None`，
//!   定位信息由 `attributes["crate"]` 承担。

use abe_core::ArchitectureFacts;

use crate::visualization::diagram::{
    DiagramEdge, DiagramEdgeRelation, DiagramNode, DiagramNodeType,
};

/// crate 节点的稳定标识（与 IR 节点 id 一样，不依赖渲染顺序）。
pub fn crate_node_id(crate_name: &str) -> String {
    format!("crate:{crate_name}")
}

/// 架构事实 → 图形节点。
///
/// 节点属性携带层号与依赖/被依赖计数，供「模型节点属性查看」使用。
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

/// 架构事实 → 图形关系（crate → crate 依赖边）。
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

/// 按层分组（层号升序，层内按 crate 名排序），供架构视图渲染 subgraph。
///
/// 返回 `(层号, crate 节点 id 列表)`。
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

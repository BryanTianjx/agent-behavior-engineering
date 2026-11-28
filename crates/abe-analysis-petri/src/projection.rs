//! Petri 网投影。

use petgraph::graph::DiGraph;
use serde::{Deserialize, Serialize};

use abe_ir::CanonicalIrPackage;

/// 一个 Petri 网节点（位置 Place）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriPlace {
    /// 位置标识。
    pub place_id: String,
    /// 位置名称。
    pub name: String,
    /// 初始标记。
    pub initial_tokens: usize,
    /// 映射回 IR 元素。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// 一个 Petri 网迁移（Transition）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriTransition {
    /// 迁移标识。
    pub transition_id: String,
    /// 迁移名称。
    pub name: String,
    /// 消耗弧（输入位置）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consumes: Vec<String>,
    /// 产生弧（输出位置）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub produces: Vec<String>,
    /// 映射回 IR 元素。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// 内部 Petri 网。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriNet {
    /// 位置。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<PetriPlace>,
    /// 迁移。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<PetriTransition>,
}

impl PetriNet {
    /// 构建用于可达性分析的图结构（位置 → 迁移 → 位置）。
    ///
    /// 节点顺序保证：**前 `places.len()` 个节点是位置，其后是迁移**，
    /// 分析器依赖这一不变式。
    pub fn to_graph(&self) -> DiGraph<String, ()> {
        let mut graph: DiGraph<String, ()> = DiGraph::new();
        let mut place_nodes: Vec<(String, petgraph::graph::NodeIndex)> = Vec::new();
        for place in &self.places {
            let node = graph.add_node(place.place_id.clone());
            place_nodes.push((place.place_id.clone(), node));
        }
        for transition in &self.transitions {
            let t_node = graph.add_node(transition.transition_id.clone());
            for input in &transition.consumes {
                if let Some((_, node)) = place_nodes.iter().find(|(id, _)| id == input) {
                    graph.add_edge(*node, t_node, ());
                }
            }
            for output in &transition.produces {
                if let Some((_, node)) = place_nodes.iter().find(|(id, _)| id == output) {
                    graph.add_edge(t_node, *node, ());
                }
            }
        }
        graph
    }
}

/// 从 Canonical IR 投影 Petri 网。
///
/// 投影是 `Projection` 映射类型：省略的部分必须在 Mapping Manifest 中声明。
pub fn project_to_petri_net(ir: &CanonicalIrPackage) -> PetriNet {
    let mut net = PetriNet::default();

    for state in &ir.states {
        net.places.push(PetriPlace {
            place_id: format!("place_{}", state.state_id),
            name: state.name.clone(),
            initial_tokens: usize::from(matches!(state.kind, abe_domain::StateKind::Initial)),
            ir_element_ref: Some(format!("state:{}", state.state_id)),
        });
    }

    for transition in &ir.transitions {
        net.transitions.push(PetriTransition {
            transition_id: format!("trans_{}", transition.transition_id),
            name: transition.trigger.name().to_string(),
            consumes: vec![format!("place_{}", transition.source_state)],
            produces: vec![format!("place_{}", transition.target_state)],
            ir_element_ref: Some(format!("transition:{}", transition.transition_id)),
        });
    }

    net
}

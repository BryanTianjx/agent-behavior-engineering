//! P/T 网（Place/Transition Net）结构、标记与点火语义。
//!
//! 首期只支持**普通 P/T 网**（整数 token、弧权重以重复弧表示）；彩色网与时间
//! Petri 网延后（ABE-ENG-001 §4）。本模块只做网结构与形式语义，不实现任何
//! Runtime 调度（ABE-ENG-001 §5：`abe-analysis-petri` 不作为通用 Runtime Scheduler）。

use std::collections::BTreeMap;

use petgraph::graph::DiGraph;
use serde::{Deserialize, Serialize};

/// 标记（Marking）：位置 → token 数。
///
/// 不变式：只保存 token 数 **大于 0** 的位置。这样同一标记只有唯一序列化形式，
/// 可达集判重与报告输出才具确定性。
pub type Marking = BTreeMap<String, usize>;

/// 一个 Petri 网位置（Place）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriPlace {
    /// 位置标识。
    pub place_id: String,
    /// 位置名称。
    pub name: String,
    /// 初始标记。
    pub initial_tokens: usize,
    /// 该位置持有 token 是否代表一次**合法结束**（终态位置）。
    ///
    /// 只有被标记为终态的位置才能吸收 token 而不构成死锁；这是区分
    /// 「正常完成」与「卡死」的唯一依据。
    #[serde(default, skip_serializing_if = "is_false")]
    pub final_marking: bool,
    /// 映射回 IR 元素。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// 一个 Petri 网迁移（Transition）。
///
/// 弧权重以「同一位置在 `consumes` / `produces` 中出现次数」表示：
/// 出现 n 次即权重 n（普通 P/T 网语义）。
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

/// 位置在迁移中出现的次数（弧权重）。
fn arc_weights<'a>(places: impl IntoIterator<Item = &'a str>) -> BTreeMap<&'a str, usize> {
    let mut weights: BTreeMap<&str, usize> = BTreeMap::new();
    for place in places {
        *weights.entry(place).or_insert(0) += 1;
    }
    weights
}

/// `serde` 辅助：`false` 时不参与序列化，保证 JSON 输出最小且稳定。
fn is_false(value: &bool) -> bool {
    !*value
}

impl PetriNet {
    /// 初始标记：所有 `initial_tokens > 0` 的位置。
    pub fn initial_marking(&self) -> Marking {
        let mut marking = Marking::new();
        for place in &self.places {
            if place.initial_tokens > 0 {
                marking.insert(place.place_id.clone(), place.initial_tokens);
            }
        }
        marking
    }

    /// 迁移的输入弧权重表。
    pub fn consumes_weights(transition: &PetriTransition) -> BTreeMap<&str, usize> {
        arc_weights(transition.consumes.iter().map(String::as_str))
    }

    /// 迁移的输出弧权重表。
    pub fn produces_weights(transition: &PetriTransition) -> BTreeMap<&str, usize> {
        arc_weights(transition.produces.iter().map(String::as_str))
    }

    /// 位置是否存在（未登记的位置不参与使能判定）。
    pub fn has_place(&self, place_id: &str) -> bool {
        self.places.iter().any(|p| p.place_id == place_id)
    }

    /// 迁移在给定标记下是否使能：每个输入位置的 token 数不少于弧权重。
    pub fn is_enabled(&self, transition: &PetriTransition, marking: &Marking) -> bool {
        Self::consumes_weights(transition)
            .into_iter()
            .all(|(place_id, weight)| {
                if !self.has_place(place_id) {
                    // 投影产生的悬空弧不应让迁移「凭空使能」
                    return false;
                }
                marking.get(place_id).copied().unwrap_or(0) >= weight
            })
    }

    /// 点火：消耗输入 token、产生输出 token。
    ///
    /// 迁移未使能时返回 `None`（调用方必须先判定使能，不得「强行点火」）。
    pub fn fire(&self, transition: &PetriTransition, marking: &Marking) -> Option<Marking> {
        if !self.is_enabled(transition, marking) {
            return None;
        }
        let mut next = marking.clone();
        for (place_id, weight) in Self::consumes_weights(transition) {
            let remaining = next.get(place_id).copied().unwrap_or(0) - weight;
            if remaining == 0 {
                next.remove(place_id);
            } else {
                next.insert(place_id.to_string(), remaining);
            }
        }
        for (place_id, weight) in Self::produces_weights(transition) {
            *next.entry(place_id.to_string()).or_insert(0) += weight;
        }
        Some(next)
    }

    /// 该标记是否代表一次合法结束：至少一个终态位置持有 token。
    pub fn is_final_marking(&self, marking: &Marking) -> bool {
        self.places.iter().any(|place| {
            place.final_marking && marking.get(&place.place_id).copied().unwrap_or(0) > 0
        })
    }

    /// 所有位置标识（按网声明顺序，保证报告确定性）。
    pub fn place_ids(&self) -> Vec<String> {
        self.places.iter().map(|p| p.place_id.clone()).collect()
    }

    /// 构建用于结构展示的图（位置 → 迁移 → 位置）。
    ///
    /// 节点顺序不变式：**前 `places.len()` 个节点是位置，其后是迁移**。
    /// 该图是结构视图（拓扑），**不是**标记可达图 —— 可达性分析见
    /// [`crate::analysis`]。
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

#[cfg(test)]
mod tests {
    use super::*;

    fn place(id: &str, tokens: usize, final_marking: bool) -> PetriPlace {
        PetriPlace {
            place_id: id.to_string(),
            name: id.to_string(),
            initial_tokens: tokens,
            final_marking,
            ir_element_ref: None,
        }
    }

    fn transition(id: &str, consumes: &[&str], produces: &[&str]) -> PetriTransition {
        PetriTransition {
            transition_id: id.to_string(),
            name: id.to_string(),
            consumes: consumes.iter().map(|s| s.to_string()).collect(),
            produces: produces.iter().map(|s| s.to_string()).collect(),
            ir_element_ref: None,
        }
    }

    fn simple_net() -> PetriNet {
        PetriNet {
            places: vec![place("p0", 1, false), place("p1", 0, true)],
            transitions: vec![transition("t0", &["p0"], &["p1"])],
        }
    }

    #[test]
    fn initial_marking_only_contains_token_positions() {
        let marking = simple_net().initial_marking();
        assert_eq!(marking.get("p0"), Some(&1));
        assert!(!marking.contains_key("p1"));
    }

    #[test]
    fn firing_moves_the_token_and_empties_the_source() {
        let net = simple_net();
        let t0 = &net.transitions[0];
        let initial = net.initial_marking();
        assert!(net.is_enabled(t0, &initial));

        let next = net.fire(t0, &initial).expect("t0 is enabled");
        assert_eq!(next.get("p1"), Some(&1));
        assert!(!next.contains_key("p0"), "consumed place must be removed");
        assert!(net.is_final_marking(&next));
    }

    #[test]
    fn multi_arc_weight_requires_enough_tokens() {
        // 弧权重 2：同一位置在 consumes 中出现两次
        let net = PetriNet {
            places: vec![place("p0", 1, false), place("p1", 0, false)],
            transitions: vec![transition("t0", &["p0", "p0"], &["p1"])],
        };
        let t0 = &net.transitions[0];
        assert!(
            !net.is_enabled(t0, &net.initial_marking()),
            "one token must not satisfy a weight-2 arc"
        );
        assert!(net.fire(t0, &net.initial_marking()).is_none());
    }

    #[test]
    fn dangling_arc_never_enables_a_transition() {
        let net = PetriNet {
            places: vec![place("p0", 1, false)],
            transitions: vec![transition("t0", &["missing"], &["p0"])],
        };
        let t0 = &net.transitions[0];
        assert!(!net.is_enabled(t0, &net.initial_marking()));
    }

    #[test]
    fn structural_graph_keeps_place_then_transition_ordering() {
        let graph = simple_net().to_graph();
        assert_eq!(graph.node_count(), 3);
        assert_eq!(
            graph.node_weight(petgraph::graph::NodeIndex::new(0)),
            Some(&"p0".to_string())
        );
        assert_eq!(
            graph.node_weight(petgraph::graph::NodeIndex::new(2)),
            Some(&"t0".to_string())
        );
    }
}

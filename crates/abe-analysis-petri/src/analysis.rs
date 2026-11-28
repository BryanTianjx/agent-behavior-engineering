//! Petri 网分析。
//!
//! 分析结果用于 PoC 验收项 POC-014：至少一个死锁 / 可达性用例可复现。

use petgraph::algo::is_cyclic_directed;
use petgraph::graph::NodeIndex;
use petgraph::Direction;

use crate::projection::PetriNet;

/// 死锁分析报告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeadlockReport {
    /// 是否存在死锁位置。
    pub has_deadlock: bool,
    /// 死锁位置。
    pub deadlock_places: Vec<String>,
}

/// 可达性分析报告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReachabilityReport {
    /// 可达位置数量。
    pub reachable_places: usize,
    /// 不可达位置。
    pub unreachable_places: Vec<String>,
    /// 是否存在环（活性风险）。
    pub has_cycle: bool,
}

/// Petri 网分析器。
#[derive(Clone, Debug, Default)]
pub struct PetriAnalyzer;

impl PetriAnalyzer {
    /// 构造分析器。
    pub fn new() -> Self {
        Self
    }

    /// 死锁分析。
    ///
    /// 判定：一个位置若既没有后继迁移（不再是任何迁移的输入），也未被标记为
    /// 终态标记，则视为死锁候选 —— 流程在该位置无法继续且不是正常结束。
    pub fn analyze_deadlock(&self, net: &PetriNet) -> DeadlockReport {
        let mut deadlock_places = Vec::new();

        for place in &net.places {
            let is_transition_input = net
                .transitions
                .iter()
                .any(|t| t.consumes.iter().any(|c| c == &place.place_id));
            let is_transition_output = net
                .transitions
                .iter()
                .any(|t| t.produces.iter().any(|p| p == &place.place_id));

            if !is_transition_input && !is_transition_output {
                // 完全孤立的既不是输入也不是输出：只有在没有初始标记时才是死锁
                if place.initial_tokens == 0 {
                    deadlock_places.push(place.place_id.clone());
                }
            } else if !is_transition_input && is_transition_output {
                // 只能被产生、不能被消耗 —— 流程在此终止但没有终态语义
                deadlock_places.push(place.place_id.clone());
            }
        }

        DeadlockReport {
            has_deadlock: !deadlock_places.is_empty(),
            deadlock_places,
        }
    }

    /// 可达性分析：从初始标记出发做广度优先遍历。
    pub fn analyze_reachability(&self, net: &PetriNet) -> ReachabilityReport {
        let graph = net.to_graph();
        let mut reachable: Vec<usize> = Vec::new();

        // 初始位置
        let mut frontier: Vec<usize> = Vec::new();
        for (index, place) in net.places.iter().enumerate() {
            if place.initial_tokens > 0 {
                reachable.push(index);
                frontier.push(index);
            }
        }

        while let Some(current) = frontier.pop() {
            let node = NodeIndex::new(current);
            for successor in graph.neighbors_directed(node, Direction::Outgoing) {
                // 只有迁移节点才有后继位置
                if successor.index() >= net.places.len() {
                    for place_node in graph.neighbors_directed(successor, Direction::Outgoing) {
                        if !reachable.contains(&place_node.index()) {
                            reachable.push(place_node.index());
                            frontier.push(place_node.index());
                        }
                    }
                }
            }
        }

        let mut unreachable_places: Vec<String> = Vec::new();
        for (index, place) in net.places.iter().enumerate() {
            if !reachable.contains(&index) {
                unreachable_places.push(place.place_id.clone());
            }
        }

        ReachabilityReport {
            reachable_places: reachable.len(),
            unreachable_places,
            has_cycle: is_cyclic_directed(&graph),
        }
    }
}

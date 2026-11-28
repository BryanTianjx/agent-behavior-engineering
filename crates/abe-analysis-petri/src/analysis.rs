//! Petri 网分析：标记可达性与死锁检测。
//!
//! 验收依据（ABE-ENG-001 §12.4 POC-014）：至少一个死锁用例与一个可达性用例
//! 可在本机复现。
//!
//! ## 语义约定
//!
//! - **可达性**：在**标记图**（marking graph）上从初始标记出发，通过迁移点火可
//!   到达的全部标记。可达位置 = 在某个可达标记中 token 数 > 0 的位置。
//! - **死锁**：一个可达标记，其中**没有任何迁移使能**，且该标记**不是**终态标记
//!   （没有终态位置持有 token）。终态位置持有 token 且没有后继迁移属于**正常
//!   结束**，不是死锁。
//! - **有界探索**：标记图可能无界，本分析器按 `max_markings` 截断。一旦截断，
//!   结论即为**不完整**：调用方必须把结论标记为 `UNKNOWN`，不得把「没找到死锁」
//!   当成「无死锁」（ABE-ENG-001 §8.3）。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::net::{Marking, PetriNet};

/// 默认标记探索上限（超出即截断，结论降级为未知）。
pub const DEFAULT_MAX_MARKINGS: usize = 10_000;

/// 死锁分析报告。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadlockReport {
    /// 是否存在死锁标记。
    pub has_deadlock: bool,
    /// 死锁所在位置（所有死锁标记中含 token 的位置并集）。
    pub deadlock_places: Vec<String>,
    /// 死锁标记本身（按发现顺序，便于复核反例）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deadlock_markings: Vec<Marking>,
    /// 探索是否因达到上限而被截断：截断时 `has_deadlock == false` **不是**证明。
    pub truncated: bool,
    /// 实际探索的标记数量。
    pub explored_markings: usize,
    /// 探索到的终态标记数量（正常结束的路径）。
    pub final_markings: usize,
}

impl DeadlockReport {
    /// 结论是否可以当作「已证明无死锁」：只有「未截断」才可采信。
    pub fn is_conclusive(&self) -> bool {
        !self.truncated
    }
}

/// 可达性分析报告。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReachabilityReport {
    /// 可达位置数量（在某个可达标记中持有 token 的位置）。
    pub reachable_places: usize,
    /// 不可达位置。
    ///
    /// **截断时不可采信**：未探索到的位置会被列在这里，因此只有
    /// `!truncated` 时该列表才构成「不可达」证据。
    pub unreachable_places: Vec<String>,
    /// 标记图中是否存在有向环：存在非空点火序列能回到同一标记（潜在活性风险）。
    ///
    /// 注意：多条路径到达同一标记（菱形汇合）**不算**环。
    pub has_cycle: bool,
    /// 是否到达过终态标记（正常结束可达）。
    pub reached_final_marking: bool,
    /// 探索是否因达到上限而被截断。
    pub truncated: bool,
    /// 实际探索的标记数量。
    pub explored_markings: usize,
}

impl ReachabilityReport {
    /// 是否所有位置都可达（仅当未截断时可采信）。
    pub fn all_places_reachable(&self) -> bool {
        self.unreachable_places.is_empty() && !self.truncated
    }
}

/// 标记图探索结果（死锁与可达性共用一次探索）。
#[derive(Clone, Debug)]
struct Exploration {
    marking_count: usize,
    reachable_places: BTreeSet<String>,
    deadlock_markings: Vec<Marking>,
    final_markings: usize,
    has_cycle: bool,
    truncated: bool,
}

/// 标记图是否存在有向环（Kahn 拓扑排序无法处理全部节点即为有环）。
///
/// 「同一条标记可由多条路径到达」（菱形汇合）**不是**环；只有存在非空点火
/// 序列回到同一标记才是环。
fn marking_graph_has_cycle(adjacency: &[BTreeSet<usize>]) -> bool {
    let mut in_degree = vec![0usize; adjacency.len()];
    for targets in adjacency {
        for target in targets {
            in_degree[*target] += 1;
        }
    }

    let mut queue: VecDeque<usize> = in_degree
        .iter()
        .enumerate()
        .filter(|(_, degree)| **degree == 0)
        .map(|(index, _)| index)
        .collect();

    let mut processed = 0usize;
    while let Some(node) = queue.pop_front() {
        processed += 1;
        for target in &adjacency[node] {
            in_degree[*target] -= 1;
            if in_degree[*target] == 0 {
                queue.push_back(*target);
            }
        }
    }

    processed < adjacency.len()
}

/// Petri 网分析器。
#[derive(Clone, Debug)]
pub struct PetriAnalyzer {
    max_markings: usize,
}

impl Default for PetriAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl PetriAnalyzer {
    /// 使用默认探索上限构造分析器。
    pub fn new() -> Self {
        Self {
            max_markings: DEFAULT_MAX_MARKINGS,
        }
    }

    /// 指定标记探索上限（`0` 按 `1` 处理：不接受「不做探索」的配置）。
    pub fn with_limit(max_markings: usize) -> Self {
        Self {
            max_markings: max_markings.max(1),
        }
    }

    /// 当前探索上限。
    pub fn max_markings(&self) -> usize {
        self.max_markings
    }

    /// 从初始标记出发做广度优先标记图探索。
    fn explore(&self, net: &PetriNet) -> Exploration {
        let initial = net.initial_marking();

        let mut nodes: Vec<Marking> = vec![initial.clone()];
        let mut index: BTreeMap<Marking, usize> = BTreeMap::new();
        index.insert(initial, 0);
        let mut adjacency: Vec<BTreeSet<usize>> = vec![BTreeSet::new()];
        let mut queue: VecDeque<usize> = VecDeque::from([0]);
        let mut reachable_places: BTreeSet<String> = BTreeSet::new();
        let mut deadlock_markings: Vec<Marking> = Vec::new();
        let mut final_markings = 0usize;
        let mut truncated = false;

        while let Some(current) = queue.pop_front() {
            let marking = nodes[current].clone();

            for place_id in marking.keys() {
                reachable_places.insert(place_id.clone());
            }

            let mut enabled_count = 0usize;
            for transition in &net.transitions {
                let Some(next) = net.fire(transition, &marking) else {
                    continue;
                };
                enabled_count += 1;

                let next_index = match index.get(&next) {
                    Some(existing) => *existing,
                    None => {
                        if nodes.len() >= self.max_markings {
                            truncated = true;
                            continue;
                        }
                        let assigned = nodes.len();
                        index.insert(next.clone(), assigned);
                        nodes.push(next);
                        adjacency.push(BTreeSet::new());
                        queue.push_back(assigned);
                        assigned
                    }
                };
                adjacency[current].insert(next_index);
            }

            if enabled_count == 0 {
                if net.is_final_marking(&marking) {
                    final_markings += 1;
                } else {
                    deadlock_markings.push(marking);
                }
            }
        }

        Exploration {
            marking_count: nodes.len(),
            reachable_places,
            deadlock_markings,
            final_markings,
            has_cycle: marking_graph_has_cycle(&adjacency),
            truncated,
        }
    }

    /// 死锁分析。
    pub fn analyze_deadlock(&self, net: &PetriNet) -> DeadlockReport {
        let exploration = self.explore(net);
        let mut deadlock_places: BTreeSet<String> = BTreeSet::new();
        for marking in &exploration.deadlock_markings {
            for place_id in marking.keys() {
                deadlock_places.insert(place_id.clone());
            }
        }

        DeadlockReport {
            has_deadlock: !exploration.deadlock_markings.is_empty(),
            deadlock_places: deadlock_places.into_iter().collect(),
            deadlock_markings: exploration.deadlock_markings,
            truncated: exploration.truncated,
            explored_markings: exploration.marking_count,
            final_markings: exploration.final_markings,
        }
    }

    /// 可达性分析。
    pub fn analyze_reachability(&self, net: &PetriNet) -> ReachabilityReport {
        let exploration = self.explore(net);
        let unreachable_places: Vec<String> = net
            .place_ids()
            .into_iter()
            .filter(|place_id| !exploration.reachable_places.contains(place_id))
            .collect();

        ReachabilityReport {
            reachable_places: exploration.reachable_places.len(),
            unreachable_places,
            has_cycle: exploration.has_cycle,
            reached_final_marking: exploration.final_markings > 0,
            truncated: exploration.truncated,
            explored_markings: exploration.marking_count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{PetriPlace, PetriTransition};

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

    /// 终态位置吸收 token 且无出边 —— 正常结束，不得判为死锁。
    #[test]
    fn terminal_sink_is_not_a_deadlock() {
        let net = PetriNet {
            places: vec![place("p0", 1, false), place("p_end", 0, true)],
            transitions: vec![transition("t0", &["p0"], &["p_end"])],
        };
        let report = PetriAnalyzer::new().analyze_deadlock(&net);
        assert!(
            !report.has_deadlock,
            "terminal marking must not be a deadlock"
        );
        assert_eq!(report.final_markings, 1);
        assert!(report.is_conclusive());
    }

    /// 非终态的「卡住」位置才是死锁。
    #[test]
    fn non_terminal_sink_is_a_deadlock() {
        let net = PetriNet {
            places: vec![place("p0", 1, false), place("p_stuck", 0, false)],
            transitions: vec![transition("t0", &["p0"], &["p_stuck"])],
        };
        let report = PetriAnalyzer::new().analyze_deadlock(&net);
        assert!(report.has_deadlock);
        assert_eq!(report.deadlock_places, vec!["p_stuck".to_string()]);
        assert_eq!(report.deadlock_markings.len(), 1);
    }

    /// 结构上「有出边」但标记不足以使能 —— 真正的 P/T 死锁。
    #[test]
    fn marking_level_deadlock_is_detected() {
        let net = PetriNet {
            places: vec![
                place("r1", 1, false),
                place("r2", 1, false),
                place("a_hold", 0, false),
                place("b_hold", 0, false),
                place("a_done", 0, true),
                place("b_done", 0, true),
            ],
            transitions: vec![
                transition("a_take_r1", &["r1"], &["a_hold"]),
                transition("b_take_r2", &["r2"], &["b_hold"]),
                transition("a_take_r2", &["a_hold", "r2"], &["a_done"]),
                transition("b_take_r1", &["b_hold", "r1"], &["b_done"]),
            ],
        };
        let report = PetriAnalyzer::new().analyze_deadlock(&net);
        assert!(report.has_deadlock, "mutual wait must be reported");
        assert_eq!(
            report.deadlock_places,
            vec!["a_hold".to_string(), "b_hold".to_string()]
        );
        assert!(!report.truncated);
    }

    #[test]
    fn unreachable_place_is_reported() {
        let net = PetriNet {
            places: vec![
                place("p0", 1, false),
                place("p1", 0, true),
                place("orphan", 0, true),
            ],
            transitions: vec![transition("t0", &["p0"], &["p1"])],
        };
        let report = PetriAnalyzer::new().analyze_reachability(&net);
        assert_eq!(report.unreachable_places, vec!["orphan".to_string()]);
        assert_eq!(report.reachable_places, 2);
        assert!(!report.all_places_reachable());
        assert!(report.reached_final_marking);
    }

    #[test]
    fn exploration_limit_marks_the_conclusion_inconclusive() {
        let net = PetriNet {
            places: vec![
                place("p0", 1, false),
                place("p1", 0, false),
                place("p2", 0, false),
            ],
            transitions: vec![
                transition("t0", &["p0"], &["p1"]),
                transition("t1", &["p1"], &["p2"]),
                transition("t2", &["p2"], &["p1"]),
            ],
        };
        let report = PetriAnalyzer::with_limit(2).analyze_reachability(&net);
        assert!(report.truncated, "exploration must report truncation");
        let deadlock = PetriAnalyzer::with_limit(2).analyze_deadlock(&net);
        assert!(deadlock.truncated);
        assert!(!deadlock.is_conclusive());
    }
}

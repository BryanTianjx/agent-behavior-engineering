//! Petri net analysis: marking reachability and deadlock detection.
//!
//! Acceptance basis (ABE-ENG-001 §12.4 POC-014): at least one deadlock case and one reachability case
//! can be reproduced locally.
//!
//! ## Semantic conventions
//!
//! - **Reachability**: on the **marking graph**, starting from the initial marking, all markings reachable
//!   by transition firing. Reachable place = a place whose token count > 0 in some reachable marking.
//! - **Deadlock**: a reachable marking in which **no transition is enabled**, and the marking is **not** a terminal marking
//!   (no terminal place holding a token). A terminal place holding a token with no successor transition is a **normal
//!   completion**, not a deadlock.
//! - **Bounded exploration**: the marking graph may be unbounded; this analyzer truncates at `max_markings`. Once truncated,
//!   the verdict is **incomplete**: the caller must mark the verdict as `UNKNOWN` and must not treat "no deadlock found"
//!   as "no deadlock" (ABE-ENG-001 §8.3).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::net::{Marking, PetriNet};

/// Default marking exploration limit (exceeding it truncates exploration and downgrades the verdict to unknown).
pub const DEFAULT_MAX_MARKINGS: usize = 10_000;

/// Deadlock analysis report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadlockReport {
    /// Whether a deadlock marking exists.
    pub has_deadlock: bool,
    /// Places where the deadlock occurs (the union of token-holding places across all deadlock markings).
    pub deadlock_places: Vec<String>,
    /// The deadlock markings themselves (in discovery order, to facilitate counterexample review).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deadlock_markings: Vec<Marking>,
    /// Whether exploration was truncated on reaching the limit: when truncated, `has_deadlock == false` is **not** proof.
    pub truncated: bool,
    /// The number of markings actually explored.
    pub explored_markings: usize,
    /// The number of terminal markings found (paths with normal completion).
    pub final_markings: usize,
}

impl DeadlockReport {
    /// Whether the verdict can be treated as "deadlock proven absent": only when not truncated is it trustworthy.
    pub fn is_conclusive(&self) -> bool {
        !self.truncated
    }
}

/// Reachability analysis report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReachabilityReport {
    /// The number of reachable places (places holding a token in some reachable marking).
    pub reachable_places: usize,
    /// Unreachable places.
    ///
    /// **Not trustworthy when truncated**: unexplored places are listed here, so only
    /// when `!truncated` does this list constitute "unreachable" evidence.
    pub unreachable_places: Vec<String>,
    /// Whether the marking graph contains a directed cycle: a non-empty firing sequence returning to the same marking (a potential liveness risk).
    ///
    /// Note: multiple paths reaching the same marking (diamond join) **do not** form a cycle.
    pub has_cycle: bool,
    /// Whether a terminal marking was ever reached (normal completion is reachable).
    pub reached_final_marking: bool,
    /// Whether exploration was truncated on reaching the limit.
    pub truncated: bool,
    /// The number of markings actually explored.
    pub explored_markings: usize,
}

impl ReachabilityReport {
    /// Whether all places are reachable (trustworthy only when not truncated).
    pub fn all_places_reachable(&self) -> bool {
        self.unreachable_places.is_empty() && !self.truncated
    }
}

/// Marking graph exploration result (deadlock and reachability share a single exploration).
#[derive(Clone, Debug)]
struct Exploration {
    marking_count: usize,
    reachable_places: BTreeSet<String>,
    deadlock_markings: Vec<Marking>,
    final_markings: usize,
    has_cycle: bool,
    truncated: bool,
}

/// Whether the marking graph contains a directed cycle (if Kahn's topological sort cannot process all nodes, a cycle exists).
///
/// "The same marking can be reached by multiple paths" (diamond join) **is not** a cycle; only a non-empty firing
/// sequence returning to the same marking is a cycle.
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

/// Petri net analyzer.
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
    /// Constructs an analyzer with the default exploration limit.
    pub fn new() -> Self {
        Self {
            max_markings: DEFAULT_MAX_MARKINGS,
        }
    }

    /// Constructs an analyzer with a specified marking exploration limit (`0` is treated as `1`: a "no exploration" configuration is not accepted).
    pub fn with_limit(max_markings: usize) -> Self {
        Self {
            max_markings: max_markings.max(1),
        }
    }

    /// The current exploration limit.
    pub fn max_markings(&self) -> usize {
        self.max_markings
    }

    /// Performs a breadth-first marking graph exploration starting from the initial marking.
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

    /// Deadlock analysis.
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

    /// Reachability analysis.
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

    /// A terminal place absorbs a token and has no outgoing edge: normal completion, must not be judged a deadlock.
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

    /// Only a non-terminal "stuck" place is a deadlock.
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

    /// Structurally "has an outgoing edge" but the marking is insufficient to enable it: a genuine P/T deadlock.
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

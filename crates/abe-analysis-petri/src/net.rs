//! P/T net (Place/Transition Net) structure, markings, and firing semantics.
//!
//! The first phase supports only **ordinary P/T nets** (integer tokens, arc weights represented by repeated arcs); colored nets and timed
//! Petri nets are deferred (ABE-ENG-001 §4). This module only handles net structure and formal semantics, and implements no
//! runtime scheduling (ABE-ENG-001 §5: `abe-analysis-petri` is not a general-purpose Runtime Scheduler).

use std::collections::BTreeMap;

use petgraph::graph::DiGraph;
use serde::{Deserialize, Serialize};

/// Marking: place → token count.
///
/// Invariant: only places with a token count **greater than 0** are stored. Thus each marking has a unique serialization,
/// making reachable-set deduplication and report output deterministic.
pub type Marking = BTreeMap<String, usize>;

/// A Petri net place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriPlace {
    /// Place identifier.
    pub place_id: String,
    /// Place name.
    pub name: String,
    /// Initial marking.
    pub initial_tokens: usize,
    /// Whether this place holding a token represents a **valid completion** (terminal place).
    ///
    /// Only places marked as terminal can absorb a token without constituting a deadlock; this is the sole
    /// basis for distinguishing "normal completion" from "stuck".
    #[serde(default, skip_serializing_if = "is_false")]
    pub final_marking: bool,
    /// Maps back to an IR element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// A Petri net transition.
///
/// Arc weights are represented by "the number of times the same place appears in `consumes` / `produces`":
/// appearing n times means a weight of n (ordinary P/T net semantics).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriTransition {
    /// Transition identifier.
    pub transition_id: String,
    /// Transition name.
    pub name: String,
    /// Consuming arcs (input places).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consumes: Vec<String>,
    /// Producing arcs (output places).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub produces: Vec<String>,
    /// Maps back to an IR element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// Internal Petri net.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriNet {
    /// Places.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<PetriPlace>,
    /// Transitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<PetriTransition>,
}

/// The number of times a place appears in a transition (arc weight).
fn arc_weights<'a>(places: impl IntoIterator<Item = &'a str>) -> BTreeMap<&'a str, usize> {
    let mut weights: BTreeMap<&str, usize> = BTreeMap::new();
    for place in places {
        *weights.entry(place).or_insert(0) += 1;
    }
    weights
}

/// `serde` helper: when `false`, it is excluded from serialization, keeping JSON output minimal and stable.
fn is_false(value: &bool) -> bool {
    !*value
}

impl PetriNet {
    /// Initial marking: all places with `initial_tokens > 0`.
    pub fn initial_marking(&self) -> Marking {
        let mut marking = Marking::new();
        for place in &self.places {
            if place.initial_tokens > 0 {
                marking.insert(place.place_id.clone(), place.initial_tokens);
            }
        }
        marking
    }

    /// The table of input arc weights for the transition.
    pub fn consumes_weights(transition: &PetriTransition) -> BTreeMap<&str, usize> {
        arc_weights(transition.consumes.iter().map(String::as_str))
    }

    /// The table of output arc weights for the transition.
    pub fn produces_weights(transition: &PetriTransition) -> BTreeMap<&str, usize> {
        arc_weights(transition.produces.iter().map(String::as_str))
    }

    /// Whether a place exists (unregistered places do not participate in enablement checks).
    pub fn has_place(&self, place_id: &str) -> bool {
        self.places.iter().any(|p| p.place_id == place_id)
    }

    /// Whether the transition is enabled under the given marking: each input place has a token count no less than its arc weight.
    pub fn is_enabled(&self, transition: &PetriTransition, marking: &Marking) -> bool {
        Self::consumes_weights(transition)
            .into_iter()
            .all(|(place_id, weight)| {
                if !self.has_place(place_id) {
                    // Dangling arcs from projection must not enable a transition "out of thin air"
                    return false;
                }
                marking.get(place_id).copied().unwrap_or(0) >= weight
            })
    }

    /// Firing: consumes input tokens and produces output tokens.
    ///
    /// Returns `None` when the transition is not enabled (the caller must check enablement first and must not "force firing").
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

    /// Whether this marking represents a valid completion: at least one terminal place holds a token.
    pub fn is_final_marking(&self, marking: &Marking) -> bool {
        self.places.iter().any(|place| {
            place.final_marking && marking.get(&place.place_id).copied().unwrap_or(0) > 0
        })
    }

    /// All place identifiers (in net declaration order, to ensure report determinism).
    pub fn place_ids(&self) -> Vec<String> {
        self.places.iter().map(|p| p.place_id.clone()).collect()
    }

    /// Builds a graph for structural display (place → transition → place).
    ///
    /// Node order invariant: **the first `places.len()` nodes are places, followed by transitions**.
    /// This graph is a structural view (topology), **not** the marking reachability graph — for reachability analysis, see
    /// [`crate::analysis`].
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
        // Arc weight 2: the same place appears twice in consumes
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

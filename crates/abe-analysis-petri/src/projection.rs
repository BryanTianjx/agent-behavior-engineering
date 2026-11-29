//! Petri net projection: Canonical IR → P/T net.
//!
//! Projection is a `Projection` mapping type (ABE-ARCH-001 §8): omitted semantic dimensions must be explicitly
//! declared and must not be silently discarded. This projection carries only the **state-machine skeleton**:
//!
//! | IR concept | P/T net element | Description |
//! | --- | --- | --- |
//! | `BehaviorState` | Place | the `initial` state holds 1 token; terminal places are marked as `final_marking` |
//! | `BehaviorTransition` | Transition | single input / single output, arc weight 1 |
//! | Concurrency, guards, actions, messages | **not modeled** | see [`OMITTED_SEMANTICS`] |
//!
//! IR v0.1 state transitions are single-source single-target, so the projection result has 1-safe state-machine semantics; genuine
//! concurrent P/T net cases are provided directly as net structures by `fixtures/petri/` to verify the analyzer itself
//! (ABE-ENG-001 §12.4 POC-014).

use abe_domain::StateKind;
use abe_ir::CanonicalIrPackage;

use crate::net::{PetriNet, PetriPlace, PetriTransition};

/// Semantic dimensions explicitly omitted by the projection (must be reported with the artifact, not silently discarded).
pub const OMITTED_SEMANTICS: &[&str] = &[
    "concurrency within a state (IR has no parallel regions in v0.1)",
    "guard expressions (carried as opaque text, never evaluated)",
    "actions and their effects",
    "messages and their ordering",
    "time and timeout semantics",
    "capability and authorisation constraints",
];

/// Projects a Petri net from Canonical IR.
///
/// Generates one place per `BehaviorState` and one transition per `BehaviorTransition`;
/// the initial state holds 1 token and terminal places are marked as valid completion places.
pub fn project_to_petri_net(ir: &CanonicalIrPackage) -> PetriNet {
    let mut net = PetriNet::default();

    for state in &ir.states {
        net.places.push(PetriPlace {
            place_id: format!("place_{}", state.state_id),
            name: state.name.clone(),
            initial_tokens: usize::from(matches!(state.kind, StateKind::Initial)),
            final_marking: state.kind.is_terminal(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_marks_initial_and_terminal_places() {
        let raw = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/tool-agent/canonical-ir.json"
        ))
        .expect("example IR readable");
        let ir = CanonicalIrPackage::from_json(&raw).expect("example IR parses");
        let net = project_to_petri_net(&ir);

        let created = net
            .places
            .iter()
            .find(|p| p.place_id == "place_CREATED")
            .expect("CREATED projected");
        assert_eq!(created.initial_tokens, 1);
        assert!(!created.final_marking);

        for terminal in ["place_SUCCEEDED", "place_FAILED", "place_CANCELLED"] {
            let place = net
                .places
                .iter()
                .find(|p| p.place_id == terminal)
                .unwrap_or_else(|| panic!("{terminal} projected"));
            assert!(place.final_marking, "{terminal} must be a final marking");
            assert_eq!(place.initial_tokens, 0);
        }

        let waiting = net
            .places
            .iter()
            .find(|p| p.place_id == "place_WAITING_TOOL")
            .expect("WAITING_TOOL projected");
        assert!(
            !waiting.final_marking,
            "waiting must not be treated as a normal end"
        );

        assert_eq!(net.transitions.len(), ir.transitions.len());
        assert_eq!(net.initial_marking().len(), 1);
        assert_eq!(OMITTED_SEMANTICS.len(), 6);
    }
}

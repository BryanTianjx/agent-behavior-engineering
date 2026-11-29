//! Alloy relational model projection.
//!
//! Same stance as the TLA+ projection: a projection is a derived view of the IR, and omitted semantic dimensions must be explicitly
//! declared (ABE-ARCH-001 §8); states / transitions / invariants must be traceable (the CV-007
//! isomorphism requirement). A projection artifact carries no "verified" conclusion (ABE-ENG-001 §8.3).

use serde::{Deserialize, Serialize};

use abe_core::Digest;
use abe_ir::CanonicalIrPackage;
use abe_model::{Property, UNENCODED_MODEL_DISCLOSURE};

/// Semantic dimensions explicitly omitted by the projection (must be reported with the artifact, never silently dropped).
pub const OMITTED_SEMANTICS: &[&str] = &[
    "temporal behaviour and liveness",
    "guard evaluation semantics",
    "runtime authorisation and capability issuance",
    "property expressions beyond opaque text",
    "environment behaviour outside the Canonical IR",
];

/// Mapping from IR states to Alloy atoms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlloyStateMapping {
    /// Element reference back to the IR, e.g. `state:WAITING_TOOL`.
    pub ir_element_ref: String,
    /// IR state identifier.
    pub state_id: String,
    /// Corresponding Alloy signature (`one sig` atom).
    pub alloy_sig: String,
}

/// Mapping from IR transitions to Alloy relational facts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlloyActionMapping {
    /// Element reference back to the IR, e.g. `transition:TR-004`.
    pub ir_element_ref: String,
    /// IR transition identifier.
    pub transition_id: String,
    /// Source state atom.
    pub source_sig: String,
    /// Target state atom.
    pub target_sig: String,
    /// Corresponding Alloy transition signature.
    pub alloy_sig: String,
    /// IR action references triggered by the transition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<String>,
}

/// Mapping from IR invariants to Alloy model lines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlloyInvariantMapping {
    /// Element reference back to the IR, e.g. `transition:TR-004`.
    pub ir_element_ref: String,
    /// IR transition identifier that declares the invariant.
    pub transition_id: String,
    /// Original invariant text.
    pub invariant: String,
    /// Projected model line (`model` must contain the invariant text of that line).
    pub projected_as: String,
}

/// Alloy projection result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlloyProjection {
    /// Projection identifier.
    pub projection_id: String,
    /// Alloy model content.
    pub model: String,
    /// Properties used by the projection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    /// Omitted semantic dimensions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
    /// State mapping (IR state -> Alloy atom).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state_variables: Vec<AlloyStateMapping>,
    /// Transition mapping (IR transition -> Alloy relation).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<AlloyActionMapping>,
    /// Invariant mapping (IR invariant -> model line).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invariant_mappings: Vec<AlloyInvariantMapping>,
    /// Whether property and invariant bodies are encoded as decidable Alloy `assert` + `check`.
    ///
    /// Currently always `false`: IR invariants are natural language, and the model keeps only traceable comments
    /// ([`UNENCODED_MODEL_DISCLOSURE`]). Callers **must not** treat "no counterexample found"
    /// as proof that a property holds.
    #[serde(default)]
    pub properties_encoded: bool,
    /// Projection input digest (Canonical IR digest).
    pub input_digest: Digest,
}

impl AlloyProjection {
    /// Digest of the projection content: the model text actually fed to the Analyzer.
    pub fn model_digest(&self) -> Digest {
        Digest::of_str(&self.model)
    }
}

/// Flatten IR source text to a single line so a one-line comment is not broken by a newline.
fn alloy_comment_safe(raw: &str) -> String {
    raw.replace(['\n', '\r'], " ")
}

/// Alloy identifiers allow only letters, digits, and underscores.
fn alloy_ident(raw: &str) -> String {
    let mut ident: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if ident.is_empty() || ident.starts_with(|ch: char| ch.is_ascii_digit()) {
        ident.insert(0, 'S');
    }
    ident
}

/// Project the Canonical IR into an Alloy relational model.
pub fn project_to_alloy(ir: &CanonicalIrPackage, properties: &[Property]) -> AlloyProjection {
    let omitted: Vec<String> = OMITTED_SEMANTICS.iter().map(|s| (*s).to_string()).collect();

    let state_variables: Vec<AlloyStateMapping> = ir
        .states
        .iter()
        .enumerate()
        .map(|(index, state)| AlloyStateMapping {
            ir_element_ref: format!("state:{}", state.state_id),
            state_id: state.state_id.as_str().to_string(),
            alloy_sig: format!("S{}_{}", index + 1, alloy_ident(state.state_id.as_str())),
        })
        .collect();

    let transitions: Vec<AlloyActionMapping> = ir
        .transitions
        .iter()
        .enumerate()
        .map(|(index, transition)| {
            // IR validation guarantees the source/target states exist; if missing, keep the original text rather than inventing a state.
            let source = state_variables
                .iter()
                .find(|mapping| mapping.state_id == transition.source_state.as_str())
                .map(|mapping| mapping.alloy_sig.clone())
                .unwrap_or_else(|| alloy_ident(transition.source_state.as_str()));
            let target = state_variables
                .iter()
                .find(|mapping| mapping.state_id == transition.target_state.as_str())
                .map(|mapping| mapping.alloy_sig.clone())
                .unwrap_or_else(|| alloy_ident(transition.target_state.as_str()));
            AlloyActionMapping {
                ir_element_ref: format!("transition:{}", transition.transition_id),
                transition_id: transition.transition_id.as_str().to_string(),
                source_sig: source,
                target_sig: target,
                alloy_sig: format!(
                    "T{}_{}",
                    index + 1,
                    alloy_ident(transition.transition_id.as_str())
                ),
                action_refs: transition
                    .action_refs
                    .iter()
                    .map(|action| action.to_string())
                    .collect(),
            }
        })
        .collect();

    let mut model = String::new();
    model.push_str("module abe_behavior\n");
    model.push_str("// Generated by abe-formal-alloy from the Canonical IR.\n");
    model.push_str(&format!("// Source IR digest: {}\n", ir.digest().as_str()));
    model.push_str(&format!(
        "// Projection: alloy:{}\n",
        ir.package_id.as_str()
    ));
    model.push_str("// Omitted semantics (declared, NOT modelled):\n");
    for dimension in &omitted {
        model.push_str(&format!("//   - {dimension}\n"));
    }
    model.push('\n');

    model.push_str("sig Actor {}\n");
    model.push_str("sig State {}\n");
    model.push_str("sig Action {}\n\n");

    model.push_str("sig Behavior {\n");
    model.push_str("  actors: set Actor,\n");
    model.push_str("  states: set State,\n");
    model.push_str("  actions: set Action\n");
    model.push_str("}\n\n");

    model.push_str("// State atoms (IR state -> Alloy atom)\n");
    for mapping in &state_variables {
        model.push_str(&format!(
            "one sig {} extends State {{}} // {}\n",
            mapping.alloy_sig, mapping.ir_element_ref
        ));
    }
    model.push('\n');

    model.push_str("sig Transition {\n");
    model.push_str("  from: one State,\n");
    model.push_str("  to: one State,\n");
    model.push_str("  triggers: set Action\n");
    model.push_str("}\n\n");

    for mapping in &transitions {
        model.push_str(&format!(
            "one sig {} extends Transition {{}} // {}\n",
            mapping.alloy_sig, mapping.ir_element_ref
        ));
    }
    model.push('\n');

    for mapping in &transitions {
        let wiring = format!(
            "{}.from = {} and {}.to = {}",
            mapping.alloy_sig, mapping.source_sig, mapping.alloy_sig, mapping.target_sig
        );
        model.push_str(&format!(
            "fact {}_wiring {{ {wiring} }}\n",
            mapping.alloy_sig
        ));
    }
    if !transitions.is_empty() {
        model.push('\n');
    }

    model.push_str("pred init[b: Behavior] {\n");
    model.push_str("  some b.states\n");
    model.push_str("}\n\n");

    // Invariants: the IR is the criterion; the projection must make every invariant traceable verbatim.
    //
    // Invariants in the IR are natural/controlled text and cannot be mechanically transcribed into Alloy formulas.
    // Only comments carry the original text: no `assert` / `check` is generated, so "no counterexample found"
    // is not evidence that any invariant holds (ABE-ENG-001 §8.3).
    let mut invariant_mappings = Vec::new();
    let mut invariant_lines = Vec::new();
    for transition in &ir.transitions {
        for (index, invariant) in transition.invariants.iter().enumerate() {
            let projected_as = format!(
                "// invariant of transition:{} (#{}): {}",
                transition.transition_id,
                index + 1,
                alloy_comment_safe(invariant)
            );
            invariant_lines.push(projected_as.clone());
            invariant_mappings.push(AlloyInvariantMapping {
                ir_element_ref: format!("transition:{}", transition.transition_id),
                transition_id: transition.transition_id.as_str().to_string(),
                invariant: invariant.clone(),
                projected_as,
            });
        }
    }

    // Property expressions are not translated into Alloy formulas (see omitted semantics);
    // only "what to check" is recorded here, with no conclusion presupposed.
    let property_lines: Vec<String> = properties
        .iter()
        .map(|property| {
            format!(
                "// property {} [{}]: {}",
                property.name,
                property.property_type.as_deref().unwrap_or("unspecified"),
                alloy_comment_safe(&property.expression)
            )
        })
        .collect();

    if !invariant_lines.is_empty() || !property_lines.is_empty() {
        model.push_str("// ===== Unencoded obligations (declared, NOT evaluated) =====\n");
        model.push_str(&format!("// {UNENCODED_MODEL_DISCLOSURE}\n"));
        model.push_str(
            "// The Canonical IR states invariants and properties as opaque text, so this model\n",
        );
        model.push_str(
            "// defines no `assert` and runs no `check` for them. The lines below are inert\n",
        );
        model.push_str("// comments kept for traceability; they are NOT checks.\n");
        for line in invariant_lines.iter().chain(property_lines.iter()) {
            model.push_str(&format!("{line}\n"));
        }
        model.push('\n');
    }

    AlloyProjection {
        projection_id: format!("alloy:{}", ir.package_id.as_str()),
        model,
        properties: properties.to_vec(),
        omitted_semantics: omitted,
        state_variables,
        transitions,
        invariant_mappings,
        properties_encoded: false,
        input_digest: ir.digest(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_sanitized_and_never_empty() {
        assert_eq!(alloy_ident("TR-001"), "TR_001");
        assert_eq!(alloy_ident("9lives"), "S9lives");
        assert_eq!(alloy_ident(""), "S");
    }
}

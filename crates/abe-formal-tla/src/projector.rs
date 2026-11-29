//! TLA+ projection.
//!
//! A projection must declare omitted semantic dimensions (ABE-ARCH-001 §8 `Projection`) and give
//! **traceable mappings** for state variables, actions, and invariants (CV-007): a projection is a derived view of the IR,
//! the IR is always the criterion. A projection artifact only says "what is fed to the tool", carrying no verification conclusion
//! (ABE-ENG-001 §8.3).

use serde::{Deserialize, Serialize};

use abe_core::Digest;
use abe_ir::CanonicalIrPackage;
use abe_model::{Property, UNENCODED_MODEL_DISCLOSURE};

/// Semantic dimensions explicitly omitted by the projection (must be reported with the artifact, never silently dropped).
pub const OMITTED_SEMANTICS: &[&str] = &[
    "message ordering and payload semantics",
    "guard evaluation semantics (guards are projected as opaque text)",
    "resource and capability authorisation",
    "time and timeout semantics",
    "environment behaviour outside the Canonical IR",
];

/// Mapping from IR states to TLA+ state values.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaStateMapping {
    /// Element reference back to the IR, e.g. `state:WAITING_TOOL`.
    pub ir_element_ref: String,
    /// IR state identifier.
    pub state_id: String,
    /// Corresponding TLA+ state value.
    pub tla_value: String,
}

/// Mapping from IR transitions to TLA+ actions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaActionMapping {
    /// Element reference back to the IR, e.g. `transition:TR-004`.
    pub ir_element_ref: String,
    /// IR transition identifier.
    pub transition_id: String,
    /// Source state.
    pub source_state: String,
    /// Target state.
    pub target_state: String,
    /// IR action references triggered by the transition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refs: Vec<String>,
}

/// Mapping from IR invariants to TLA+ module lines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaInvariantMapping {
    /// Element reference back to the IR, e.g. `transition:TR-004`.
    pub ir_element_ref: String,
    /// IR transition identifier that declares the invariant.
    pub transition_id: String,
    /// Original invariant text.
    pub invariant: String,
    /// Projected module line (`module` must contain the invariant text of that line).
    pub projected_as: String,
}

/// TLA+ projection result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaProjection {
    /// Projection identifier.
    pub projection_id: String,
    /// TLA+ module content.
    pub module: String,
    /// Properties used by the projection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    /// Omitted semantic dimensions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
    /// State variable mapping (IR state -> TLA+ state value).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state_variables: Vec<TlaStateMapping>,
    /// Action mapping (IR transition -> TLA+ action).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<TlaActionMapping>,
    /// Invariant mapping (IR invariant -> module line).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invariant_mappings: Vec<TlaInvariantMapping>,
    /// Whether property and invariant bodies are encoded as decidable TLA+ predicates.
    ///
    /// Currently always `false`: IR invariants are natural language, and the projection gives only traceable comments
    /// ([`UNENCODED_MODEL_DISCLOSURE`]). Callers **must not** treat the tool's
    /// "no error" as proof that a property holds.
    #[serde(default)]
    pub properties_encoded: bool,
    /// Projection input digest (Canonical IR digest).
    pub input_digest: Digest,
}

impl TlaProjection {
    /// Digest of the projection content: the module text actually fed to TLC.
    pub fn model_digest(&self) -> Digest {
        Digest::of_str(&self.module)
    }
}

/// Escape a string into TLA+ string-literal content.
fn tla_escape(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Flatten IR source text to a single line and neutralize comment terminators so `(* … *)` blocks are not broken.
fn tla_comment_safe(raw: &str) -> String {
    raw.replace(['\n', '\r'], " ").replace("*)", "* )")
}

/// The root module name corresponding to the projection identifier.
///
/// TLC / SANY require that the `.tla` file-name stem and the module header's `---- MODULE <name> ----`
/// **match exactly**, otherwise parsing is rejected with `File name '<stem>' does not match the name '<module>' of
/// the top level module it contains.` — that is, whenever the two differ,
/// the capability "install the tool and it verifies" does not in fact exist (QA-001).
///
/// Therefore the module name and the on-disk file name are produced by **the same function**: identifiers keep only letters/digits/underscores,
/// all other characters fold to `_` (TLA+ identifiers disallow `-`, `:`, `.`), and do not start with a digit.
/// `TlcRunner::materialize` also checks that the module header matches it, failing closed on a mismatch.
pub fn module_name(artifact_id: &str) -> String {
    let mut name: String = artifact_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() {
        name.push_str("ABehavior");
    }
    if name.starts_with(|ch: char| ch.is_ascii_digit()) {
        name.insert_str(0, "M_");
    }
    name
}

/// Read the root module name from the module text (the `---- MODULE <name> ----` line).
pub fn declared_module_name(module: &str) -> Option<&str> {
    module.lines().find_map(|line| {
        let name = line
            .trim()
            .strip_prefix("---- MODULE ")?
            .strip_suffix(" ----")?;
        (!name.is_empty()).then_some(name)
    })
}

/// Project the Canonical IR into a TLA+ module.
pub fn project_to_tla(ir: &CanonicalIrPackage, properties: &[Property]) -> TlaProjection {
    let omitted: Vec<String> = OMITTED_SEMANTICS.iter().map(|s| (*s).to_string()).collect();

    let state_variables: Vec<TlaStateMapping> = ir
        .states
        .iter()
        .map(|state| TlaStateMapping {
            ir_element_ref: format!("state:{}", state.state_id),
            state_id: state.state_id.as_str().to_string(),
            tla_value: state.state_id.as_str().to_string(),
        })
        .collect();

    let actions: Vec<TlaActionMapping> = ir
        .transitions
        .iter()
        .map(|transition| TlaActionMapping {
            ir_element_ref: format!("transition:{}", transition.transition_id),
            transition_id: transition.transition_id.as_str().to_string(),
            source_state: transition.source_state.as_str().to_string(),
            target_state: transition.target_state.as_str().to_string(),
            action_refs: transition
                .action_refs
                .iter()
                .map(|action| action.to_string())
                .collect(),
        })
        .collect();

    let mut module = String::new();
    let projection_id = format!("tla:{}", ir.package_id.as_str());
    // The module name and on-disk file name must match (a hard TLC/SANY requirement, QA-001): the file name is generated by
    // `TlcRunner::materialize` with the same `module_name()`.
    let root_module = module_name(&projection_id);
    module.push_str(&format!("---- MODULE {root_module} ----\n"));
    module.push_str("EXTENDS Naturals, FiniteSets\n\n");

    module.push_str("(* Generated by abe-formal-tla from the Canonical IR.\n");
    module.push_str(&format!("   Source IR digest: {}\n", ir.digest().as_str()));
    module.push_str(&format!("   Projection: tla:{}\n", ir.package_id.as_str()));
    module.push_str("   Omitted semantics (declared, NOT modelled):\n");
    for dimension in &omitted {
        module.push_str(&format!("     - {dimension}\n"));
    }
    module.push_str("*)\n\n");

    module.push_str("States == {\n");
    for (index, mapping) in state_variables.iter().enumerate() {
        let separator = if index + 1 == state_variables.len() {
            ""
        } else {
            ","
        };
        module.push_str(&format!(
            "  \"{}\"{separator}\n",
            tla_escape(&mapping.tla_value)
        ));
    }
    module.push_str("}\n\n");

    module.push_str("Actions == {\n");
    for (index, mapping) in actions.iter().enumerate() {
        let separator = if index + 1 == actions.len() { "" } else { "," };
        module.push_str(&format!(
            "  \"{}\"{separator}\n",
            tla_escape(&mapping.transition_id)
        ));
    }
    module.push_str("}\n\n");

    module.push_str("StateVariableMap == [\n");
    for (index, mapping) in state_variables.iter().enumerate() {
        let separator = if index + 1 == state_variables.len() {
            ""
        } else {
            ","
        };
        module.push_str(&format!(
            "  \"{}\" |-> \"{}\"{separator}\n",
            tla_escape(&mapping.state_id),
            tla_escape(&mapping.tla_value)
        ));
    }
    module.push_str("]\n\n");

    module.push_str("ActionMap == [\n");
    for (index, mapping) in actions.iter().enumerate() {
        let separator = if index + 1 == actions.len() { "" } else { "," };
        let ir_actions = mapping
            .action_refs
            .iter()
            .map(|action| format!("\"{}\"", tla_escape(action)))
            .collect::<Vec<_>>()
            .join(", ");
        module.push_str(&format!(
            "  \"{}\" |-> [from |-> \"{}\", to |-> \"{}\", ir_actions |-> {{{}}}]{separator}\n",
            tla_escape(&mapping.transition_id),
            tla_escape(&mapping.source_state),
            tla_escape(&mapping.target_state),
            ir_actions
        ));
    }
    module.push_str("]\n\n");

    // Invariants: the IR is the criterion; the projection must make every invariant traceable verbatim (CV-007).
    //
    // Invariants in the IR are natural/controlled text and cannot be mechanically transcribed into decidable predicates.
    // Forging `Invariant_X == TRUE` (or any vacuously true definition) creates the appearance that "a name exists =
    // it has been checked": once it is added to a `.cfg`'s `INVARIANT` list, TLC will
    // check a vacuously true predicate and report "no error" (ABE-ENG-001 §8.3).
    // Therefore only traceable original text in **comment** form is kept here, with no TLA+ definitions generated,
    // and `properties_encoded == false` is bound to it.
    let mut invariant_mappings = Vec::new();
    let mut invariant_lines = Vec::new();
    for transition in &ir.transitions {
        for (index, invariant) in transition.invariants.iter().enumerate() {
            let name = format!(
                "Invariant_{}_{}",
                transition
                    .transition_id
                    .as_str()
                    .replace(['-', ':', '.'], "_"),
                index + 1
            );
            let projected_as = format!(
                "invariant {name}: transition:{} #{}: {}",
                transition.transition_id,
                index + 1,
                tla_comment_safe(invariant)
            );
            invariant_lines.push(projected_as.clone());
            invariant_mappings.push(TlaInvariantMapping {
                ir_element_ref: format!("transition:{}", transition.transition_id),
                transition_id: transition.transition_id.as_str().to_string(),
                invariant: invariant.clone(),
                projected_as,
            });
        }
    }

    let property_lines: Vec<String> = properties
        .iter()
        .map(|property| {
            format!(
                "property {} [{}]: {}",
                property.name,
                property.property_type.as_deref().unwrap_or("unspecified"),
                tla_comment_safe(&property.expression)
            )
        })
        .collect();

    if !invariant_lines.is_empty() || !property_lines.is_empty() {
        module.push_str("(* ===== Unencoded obligations (declared, NOT evaluated) =====\n");
        module.push_str(&format!("   {UNENCODED_MODEL_DISCLOSURE}\n"));
        module.push_str(
            "   The Canonical IR states invariants and properties as opaque text, so this module\n",
        );
        module.push_str(
            "   defines no TLA+ predicate for them: the generated `.cfg` carries no `INVARIANT`\n",
        );
        module.push_str(
            "   entry, and its `SPECIFICATION Spec` names only the structural `Spec` operator\n",
        );
        module.push_str(
            "   (`Init /\\ [][Next]_vars`) rather than any obligation. The lines below are inert\n",
        );
        module.push_str("   comments kept for traceability; they are NOT definitions.\n");
        for line in invariant_lines.iter().chain(property_lines.iter()) {
            module.push_str(&format!("   {line}\n"));
        }
        module.push_str("   ===== *)\n\n");
    }

    module.push_str("VARIABLE state\n");
    module.push_str("vars == <<state>>\n");
    module.push_str("Init == state \\in States\n");
    module.push_str("Next == \\E a \\in Actions: state' \\in States\n");
    // `SPECIFICATION Spec` is the standard entry point in a TLC configuration; the module must really define `Spec`,
    // otherwise, even after "config and code are aligned", the tool still fails on an unknown operator (QA-002).
    module.push_str("Spec == Init /\\ [][Next]_vars\n\n");

    module.push_str("====\n");

    TlaProjection {
        projection_id,
        module,
        properties: properties.to_vec(),
        omitted_semantics: omitted,
        state_variables,
        actions,
        invariant_mappings,
        properties_encoded: false,
        input_digest: ir.digest(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_handles_backslash_and_quote() {
        assert_eq!(tla_escape("a\\b\"c"), "a\\\\b\\\"c");
    }
}

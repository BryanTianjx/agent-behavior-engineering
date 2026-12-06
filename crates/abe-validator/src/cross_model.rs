//! Cross-model consistency verification (CV rule engine).
//!
//! Per the cross-model checklist in ABE-ARCH-001 §9:
//! - CV-001 HTN <-> BPMN: task decomposition covers process activities; unmapped tasks must be explicitly declared
//! - CV-002 BPMN <-> SDL: state transitions triggered by process nodes are legal; exception branches agree with terminal states
//! - CV-003 BPMN <-> MSC: process activities requiring external interaction have corresponding interaction scenarios
//! - CV-004 MSC <-> SDL: message receive/send agrees with the current state and transition guards
//! - CV-005 SDL <-> Petri Net: concurrent states, synchronization conditions, and resource constraints do not conflict
//! - CV-006 IR <-> DMN/Policy: decision results do not violate behavior constraints or authorization requirements
//! - CV-007 IR <-> TLA+: state variables, actions, and invariants have traceable mappings
//! - CV-008 IR <-> UPPAAL: timing constraints are fully mapped, clock assumptions are explicit
//! - CV-009 IR <-> Runtime: the Runtime Contract covers required and prohibited behaviors
//! - CV-010 Runtime <-> Evidence: event links are complete, and evidence meets provenance, integrity, and trust-level requirements
//!
//! **Key design**: Canonical IR is the **join key**.
//! Each model view is a derived projection of the IR; cross-model checks answer
//! "whether this derived view faithfully reflects the IR and whether the views are mutually consistent".
//! The IR is always the criterion; the views are the defendant.
//!
//! **The rules in this module only judge mapping and coverage, not whether formal properties hold.**
//! For example, CV-007 checks "whether the TLA+ module is traceable to the IR's states / actions / invariants",
//! not whether TLC verification passed; when external tools are unavailable, the verdict is given by the Verifier layer as
//! `UNKNOWN` and must not be mapped to a pass.
//!
//! Constraint (ABE-ENG-001 §5): this crate does **not** directly invoke external formal tools.

use abe_contract::RuntimeContract;
use abe_diagnostics::{Diagnostic, DiagnosticBuilder, DiagnosticCategory, DiagnosticCode};
use abe_domain::Message;
use abe_evidence::{
    EvidenceEnvelope, EvidenceType, ProducerKind, TrustLevel, TrustPolicy, VerificationStatus,
};
use abe_ir::{BehaviorTransition, CanonicalIrPackage, TransitionTrigger};
use abe_model::ModelAst;
use serde::{Deserialize, Serialize};

/// Minimal projection of a runtime event.
///
/// Defined within this crate to avoid `abe-validator` (L3) depending backwards on
/// `abe-conformance` (L5); adapted by an upper layer.
#[derive(Clone, Debug)]
pub struct EventRef<'a> {
    /// Event identifier.
    pub event_id: &'a str,
    /// Owning execution.
    pub execution_id: &'a str,
    /// Associated IR element reference.
    pub behavior_element_refs: &'a [String],
}

/// Cross-model check input.
///
/// A view field of `None` means that view was not projected; the corresponding rule **produces no diagnostic**
/// (rather than defaulting to a pass; when a view is missing, the rule's conclusion is "not evaluated").
#[derive(Clone, Copy, Debug)]
pub struct CrossModelInput<'a> {
    /// Canonical IR (source of the criterion).
    pub ir: &'a CanonicalIrPackage,
    /// MSC view.
    pub msc: Option<&'a ModelAst>,
    /// SDL view.
    pub sdl: Option<&'a ModelAst>,
    /// BPMN view.
    pub bpmn: Option<&'a ModelAst>,
    /// Runtime Contract.
    pub contract: Option<&'a RuntimeContract>,
    /// Evidence.
    pub evidence: &'a [EvidenceEnvelope],
    /// Runtime events.
    pub events: &'a [EventRef<'a>],
    /// Petri Net view (CV-005).
    pub petri: Option<&'a PetriView>,
    /// DMN / Policy decision view (CV-006).
    pub decision: Option<&'a DecisionView>,
    /// TLA+ projection view (CV-007).
    pub tla: Option<&'a TlaView>,
    /// UPPAAL timed automaton view (CV-008).
    pub uppaal: Option<&'a UppaalView>,
}

impl<'a> CrossModelInput<'a> {
    /// Construct input containing only the IR.
    pub fn new(ir: &'a CanonicalIrPackage) -> Self {
        Self {
            ir,
            msc: None,
            sdl: None,
            bpmn: None,
            contract: None,
            evidence: &[],
            events: &[],
            petri: None,
            decision: None,
            tla: None,
            uppaal: None,
        }
    }
}

/// Cross-model rule.
///
/// Rules may be distributed across crates at different layers (as long as the dependency direction is not violated);
/// the caller composes them into a rule set.
pub trait CrossModelRule: Send + Sync {
    /// Rule number, for example `CV-002`.
    fn rule_id(&self) -> &'static str;
    /// Rule description.
    fn description(&self) -> &'static str;
    /// Execute the check.
    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic>;
}

/// Cross-model check report.
#[derive(Clone, Debug, Default)]
pub struct CrossModelReport {
    /// Diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// Rules executed.
    pub rules_evaluated: Vec<String>,
}

impl CrossModelReport {
    /// Whether it passed (no Error-level diagnostics).
    pub fn passed(&self) -> bool {
        !self.diagnostics.iter().any(|d| d.is_blocking())
    }

    /// Number of blocking diagnostics.
    pub fn blocking_count(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.is_blocking()).count()
    }
}

/// Cross-model verifier.
#[derive(Default)]
pub struct CrossModelValidator {
    rules: Vec<Box<dyn CrossModelRule>>,
}

impl CrossModelValidator {
    /// Construct a verifier.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a rule.
    pub fn register(&mut self, rule: Box<dyn CrossModelRule>) -> &mut Self {
        self.rules.push(rule);
        self
    }

    /// Number of rules.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether there are no rules.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Execute all rules.
    pub fn validate(&self, input: &CrossModelInput<'_>) -> CrossModelReport {
        let mut report = CrossModelReport::default();
        for rule in &self.rules {
            report.rules_evaluated.push(rule.rule_id().to_string());
            report.diagnostics.extend(rule.check(input));
        }
        report
    }
}

// ------------------------------------------------------------------
// Derived view projections (L3 local mirrors)
// ------------------------------------------------------------------
//
// `abe-validator` is at L3; per `docs/architecture/dependency-direction.md`
// it **must not** depend on L4 projection crates (`abe-analysis-petri` / `abe-formal-tla`, etc.).
// Therefore we define minimal structural mirrors of these projection artifacts here, to be filled by upper layers after projection;
// this uses the same strategy as [`EventRef`]. The mirrors carry only "mapping and coverage" information,
// and carry no conclusion of the form "formal properties have been verified".

/// Petri Net place (mirror of `abe-analysis-petri`'s `PetriPlace`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriPlaceView {
    /// Place identifier.
    pub place_id: String,
    /// Place name.
    pub name: String,
    /// Initial marking count.
    pub initial_tokens: usize,
    /// Element reference mapped back to the IR, for example `state:WAITING_TOOL`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// Petri Net transition (mirror of `abe-analysis-petri`'s `PetriTransition`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriTransitionView {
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
    /// Element reference mapped back to the IR, for example `transition:TR-004`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<String>,
}

/// Petri Net view.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetriView {
    /// Places.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<PetriPlaceView>,
    /// Transitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<PetriTransitionView>,
}

/// DMN / Policy decision rule (a row in a decision table).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionRuleView {
    /// Rule identifier.
    pub rule_id: String,
    /// Decision result: `allow` or `deny`.
    pub outcome: String,
    /// The behavior action this rule applies to (IR `action_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_ref: Option<String>,
    /// The capability declared by the rule; the authorization verdict must agree with the IR's capability requirement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// IR constraints explicitly acknowledged by the rule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraint_refs: Vec<String>,
}

/// DMN / Policy decision view.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionView {
    /// Decision identifier.
    pub decision_id: String,
    /// Decision rules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<DecisionRuleView>,
}

/// TLA+ projection view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlaView {
    /// Projection identifier.
    pub projection_id: String,
    /// TLA+ module content.
    pub module: String,
}

/// A clock in the UPPAAL timed automaton view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimedClockView {
    /// Clock identifier.
    pub clock_id: String,
    /// Element reference mapped back to the IR, for example `action:dispatch_read_tool`.
    pub ir_element_ref: String,
    /// Upper time bound (milliseconds).
    pub bound_ms: u64,
    /// Clock assumptions (monotonicity, granularity, no drift, etc.); **must not be empty**.
    pub assumption: String,
}

/// UPPAAL timed automaton view.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UppaalView {
    /// Model identifier.
    pub model_id: String,
    /// Clocks and timing constraints.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clocks: Vec<TimedClockView>,
}

/// Construct a cross-model diagnostic builder for a given rule number.
fn cross_model(rule_number: u16, message: impl Into<String>) -> DiagnosticBuilder {
    Diagnostic::error(
        DiagnosticCode::new(DiagnosticCategory::CrossModel, rule_number),
        message,
    )
}

/// Determine whether an element reference of the form `kind:id` exists in the IR.
///
/// Only prefix validity and identifier existence are judged; a kind/identifier mismatch belongs to reference integrity
/// (ABE-SEM-001).
fn ir_element_exists(ir: &CanonicalIrPackage, raw: &str) -> bool {
    let Some((prefix, id)) = raw.split_once(':') else {
        return false;
    };
    let known_prefix = matches!(
        prefix,
        "agent"
            | "requirement"
            | "actor"
            | "goal"
            | "task"
            | "action"
            | "state"
            | "transition"
            | "interaction"
            | "workflow"
            | "constraint"
            | "evidence"
            | "resource"
            | "message"
    );
    known_prefix && ir.known_element_ids().iter().any(|known| known == id)
}

/// Parse a string set of the form `Name == {"a", "b"}` in a TLA+ module.
fn tla_set_members(module: &str, name: &str) -> Vec<String> {
    let marker = format!("{name} ==");
    let Some(start) = module.find(&marker) else {
        return Vec::new();
    };
    let rest = &module[start + marker.len()..];
    let Some(open) = rest.find('{') else {
        return Vec::new();
    };
    let rest = &rest[open + 1..];
    let Some(close) = rest.find('}') else {
        return Vec::new();
    };
    rest[..close]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(|token| token.to_string())
        .collect()
}

// ------------------------------------------------------------------
// Built-in rules for CV-002 / CV-003 / CV-004 / CV-009
// ------------------------------------------------------------------

/// CV-002 -- BPMN <-> SDL consistency.
///
/// Assertions:
/// 1. Every transition in the SDL view must have a counterpart in the IR;
///    The SDL must not allow paths that the IR does not authorize.
/// 2. Every activity in the BPMN view must map to some Action in the IR.
pub struct Cv002Rule;

impl CrossModelRule for Cv002Rule {
    fn rule_id(&self) -> &'static str {
        "CV-002"
    }

    fn description(&self) -> &'static str {
        "BPMN / SDL views must be consistent with the Canonical IR"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        if let Some(sdl) = input.sdl {
            for transition in &sdl.transitions {
                let authorized = input.ir.transitions.iter().any(|t| {
                    t.source_state == transition.source_state
                        && t.target_state == transition.target_state
                });
                if !authorized {
                    out.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::CrossModel, 2),
                            format!(
                                "SDL permits the transition `{}` -> `{}` that the Canonical IR does not authorize",
                                transition.source_state, transition.target_state
                            ),
                        )
                        .element_ref(format!("state:{}", transition.source_state))
                        .element_ref(format!("state:{}", transition.target_state))
                        .remediation(
                            "add the transition to the Canonical IR or correct the SDL model",
                        )
                        .build(),
                    );
                }
            }
        }

        if let Some(bpmn) = input.bpmn {
            for activity in &bpmn.messages {
                let mapped = activity
                    .node
                    .ir_element_ref
                    .as_ref()
                    .and_then(|r| input.ir.action(r.as_str()));
                if mapped.is_none() {
                    out.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::CrossModel, 2),
                            format!(
                                "BPMN activity `{}` is not mapped to any Canonical IR action",
                                activity.node.name
                            ),
                        )
                        .element_ref(format!("bpmn:{}", activity.node.node_id))
                        .remediation(
                            "map the BPMN activity to an IR action through the abe:irElementRef extension",
                        )
                        .build(),
                    );
                }
            }
        }

        out
    }
}

/// CV-003 -- BPMN <-> MSC interaction completeness.
///
/// Assertions:
/// 1. Every message declared by an interaction scenario must appear in the MSC view;
/// 2. Actions requiring external interaction (those declaring a capability requirement)
///    must have a message emitted by their actor covered by some interaction scenario.
pub struct Cv003Rule;

impl CrossModelRule for Cv003Rule {
    fn rule_id(&self) -> &'static str {
        "CV-003"
    }

    fn description(&self) -> &'static str {
        "process activities that need external interaction must have a matching interaction scenario"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        if let Some(msc) = input.msc {
            for interaction in &input.ir.interactions {
                for message_ref in &interaction.message_refs {
                    let message = input
                        .ir
                        .messages
                        .iter()
                        .find(|m| &m.message_id == message_ref);
                    let message = match message {
                        Some(m) => m,
                        None => continue, // reference integrity is handled by ABE-SEM-001
                    };
                    let present = msc.messages.iter().any(|n| n.node.name == message.name);
                    if !present {
                        out.push(
                            Diagnostic::error(
                                DiagnosticCode::new(DiagnosticCategory::CrossModel, 3),
                                format!(
                                    "the interaction scenario `{}` requires the message `{}` but the MSC view does not contain it",
                                    interaction.name, message.name
                                ),
                            )
                            .element_ref(format!("interaction:{}", interaction.interaction_id))
                            .element_ref(format!("message:{}", message.message_id))
                            .remediation(
                                "regenerate the MSC view or remove the message from the interaction scenario",
                            )
                            .build(),
                        );
                    }
                }
            }
        }

        // Actions requiring external interaction must have a message covered by an interaction scenario
        let covered_actors = covered_message_actors(input);
        for action in &input.ir.actions {
            if action.capability_requirements.is_empty() {
                continue;
            }
            if !covered_actors
                .iter()
                .any(|a| a == action.actor_ref.as_str())
            {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 3),
                        format!(
                            "action `{}` requires an external interaction but no interaction scenario covers a message sent by `{}`",
                            action.action_id, action.actor_ref
                        ),
                    )
                    .element_ref(format!("action:{}", action.action_id))
                    .element_ref(format!("actor:{}", action.actor_ref))
                    .remediation("declare an interaction scenario covering the external call")
                    .build(),
                );
            }
        }

        out
    }
}

/// Senders of messages covered by an interaction scenario.
fn covered_message_actors(input: &CrossModelInput<'_>) -> Vec<String> {
    let mut actors = Vec::new();
    for interaction in &input.ir.interactions {
        for message_ref in &interaction.message_refs {
            if let Some(message) = input
                .ir
                .messages
                .iter()
                .find(|m| &m.message_id == message_ref)
            {
                actors.push(message.sender_ref.as_str().to_string());
            }
        }
    }
    actors.sort();
    actors.dedup();
    actors
}

/// CV-004 -- MSC <-> SDL interaction and state consistency.
///
/// Assertion: the state declared by every **incoming-direction** message (response) in the IR
/// must have a transition in the SDL view that starts from that state and is triggered by that message.
///
/// The diagnostic message matches the example in ABE-ENG-001 Appendix B:
/// `MSC response is not enabled by the current SDL state`.
pub struct Cv004Rule;

impl CrossModelRule for Cv004Rule {
    fn rule_id(&self) -> &'static str {
        "CV-004"
    }

    fn description(&self) -> &'static str {
        "messages must be enabled by the current state in the SDL view"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        let sdl = match input.sdl {
            Some(sdl) => sdl,
            None => return out,
        };

        for message in &input.ir.messages {
            if message.direction != abe_domain::MessageDirection::Receive {
                continue;
            }
            let state_ref = match &message.state_ref {
                Some(s) => s,
                None => continue,
            };

            let enabled = sdl
                .transitions
                .iter()
                .any(|t| t.source_state == *state_ref && sdl_trigger_matches(t, message));

            if !enabled {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 4),
                        "MSC response is not enabled by the current SDL state",
                    )
                    .element_ref(format!("state:{}", state_ref))
                    .element_ref(format!("message:{}", message.message_id))
                    .remediation("Add a legal transition or correct the MSC interaction")
                    .build(),
                );
            }
        }

        out
    }
}

/// Whether a transition in the SDL view is triggered by that message.
fn sdl_trigger_matches(transition: &abe_model::TransitionNode, message: &Message) -> bool {
    let trigger = transition.trigger.trim();
    trigger == message.name
        || trigger == message.message_id.as_str()
        || trigger.contains(message.name.as_str())
        || trigger.contains(message.message_id.as_str())
}

/// CV-009 -- IR <-> Runtime contract coverage.
///
/// Assertion: the Runtime Contract must cover all states and transitions of the IR,
/// and constraints marked `prohibition` in the IR must appear in the contract's prohibited behaviors.
pub struct Cv009Rule;

impl CrossModelRule for Cv009Rule {
    fn rule_id(&self) -> &'static str {
        "CV-009"
    }

    fn description(&self) -> &'static str {
        "the Runtime Contract must cover the required and prohibited behaviour"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        let contract = match input.contract {
            Some(c) => c,
            None => return out,
        };

        for state in &input.ir.states {
            if contract.state(state.state_id.as_str()).is_none() {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 9),
                        format!(
                            "the Runtime Contract does not cover the state `{}`",
                            state.state_id
                        ),
                    )
                    .element_ref(format!("state:{}", state.state_id))
                    .remediation("recompile the contract from the validated IR")
                    .build(),
                );
            }
        }

        for transition in &input.ir.transitions {
            let covered = contract.allowed_transitions.iter().any(|t| {
                t.source_state == transition.source_state
                    && t.target_state == transition.target_state
            });
            if !covered {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 9),
                        format!(
                            "the Runtime Contract does not cover the transition `{}` -> `{}`",
                            transition.source_state, transition.target_state
                        ),
                    )
                    .element_ref(format!("transition:{}", transition.transition_id))
                    .remediation("recompile the contract from the validated IR")
                    .build(),
                );
            }
        }

        for constraint in &input.ir.constraints {
            if constraint.constraint_type != "prohibition" {
                continue;
            }
            let covered = contract
                .prohibited_behaviors
                .iter()
                .any(|p| p.prohibition_id == constraint.constraint_id);
            if !covered {
                out.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::CrossModel, 9),
                        format!(
                            "the prohibition `{}` is not present in the Runtime Contract's prohibited behaviours",
                            constraint.constraint_id
                        ),
                    )
                    .element_ref(format!("constraint:{}", constraint.constraint_id))
                    .remediation("recompile the contract from the validated IR")
                    .build(),
                );
            }
        }

        out
    }
}

// ------------------------------------------------------------------
// Built-in rules for CV-001 / CV-005 / CV-006 / CV-007 / CV-008 / CV-010
// ------------------------------------------------------------------

/// IR extension key: explicitly declare unmapped BPMN activities.
///
/// The value must be an array of strings, whose elements may be BPMN node identifiers or node names.
/// This extension only carries a "declaration" and does not change the semantics of the Canonical IR (ABE-ADR-001).
pub const UNMAPPED_BPMN_ACTIVITIES_EXTENSION: &str = "abe:unmappedBpmnActivities";

/// CV-001 -- HTN <-> BPMN task decomposition coverage.
///
/// Assertions:
/// 1. A BPMN activity's `abe:irElementRef` must resolve to the Canonical IR;
/// 2. Activities mapped to Action / Transition / Workflow must be covered by task decomposition:
///    there must be a traceability link with `link_type = decomposes_to` and a source element of `task:*` pointing to it;
/// 3. Unmapped activities (without `irElementRef`) must be explicitly declared in the IR extension
///    [`UNMAPPED_BPMN_ACTIVITIES_EXTENSION`] and must not be implicitly ignored.
pub struct Cv001Rule;

impl CrossModelRule for Cv001Rule {
    fn rule_id(&self) -> &'static str {
        "CV-001"
    }

    fn description(&self) -> &'static str {
        "HTN task decomposition must cover every BPMN activity, and unmapped activities must be declared explicitly"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let bpmn = match input.bpmn {
            Some(bpmn) => bpmn,
            None => return Vec::new(),
        };

        let covered = decomposition_covered_elements(input.ir);
        let declared = declared_unmapped_activities(input.ir);
        let mut out = Vec::new();

        for activity in &bpmn.messages {
            let node_ref = format!("bpmn:{}", activity.node.node_id);
            match &activity.node.ir_element_ref {
                Some(reference) => {
                    let raw = reference.as_str();
                    let normalized = match normalize_element_ref(input.ir, raw) {
                        Some(normalized) => normalized,
                        None => {
                            out.push(
                                cross_model(
                                    1,
                                    format!(
                                        "the BPMN activity `{}` maps to `{raw}`, which does not exist in the Canonical IR",
                                        activity.node.name
                                    ),
                                )
                                .element_ref(node_ref)
                                .element_ref(raw.to_string())
                                .remediation(
                                    "correct the abe:irElementRef extension or add the element to the Canonical IR",
                                )
                                .build(),
                            );
                            continue;
                        }
                    };
                    if !decomposition_covers(&covered, &normalized) {
                        out.push(
                            cross_model(
                                1,
                                format!(
                                    "the BPMN activity `{}` is mapped to `{normalized}` but no HTN task decomposition covers it",
                                    activity.node.name
                                ),
                            )
                            .element_ref(node_ref)
                            .element_ref(normalized)
                            .remediation(
                                "declare a `decomposes_to` trace link from the owning task, or mark the activity as unmapped",
                            )
                            .build(),
                        );
                    }
                }
                None => {
                    let node_id = activity.node.node_id.as_str();
                    if !declared
                        .iter()
                        .any(|entry| entry == node_id || entry == &activity.node.name)
                    {
                        out.push(
                            cross_model(
                                1,
                                format!(
                                    "the BPMN activity `{}` is neither mapped to the IR nor declared unmapped",
                                    activity.node.name
                                ),
                            )
                            .element_ref(node_ref)
                            .remediation(format!(
                                "map it through abe:irElementRef, or list it in the IR extension `{UNMAPPED_BPMN_ACTIVITIES_EXTENSION}`"
                            ))
                            .build(),
                        );
                    }
                }
            }
        }

        out
    }
}

/// Normalize a BPMN activity's mapping reference into `kind:id` form.
///
/// The BPMN backend's `abe:irElementRef` writes only a bare identifier (the `id` attribute),
/// so bare identifiers are resolved as Action / Task in the IR; prefixed references are validated as-is.
fn normalize_element_ref(ir: &CanonicalIrPackage, raw: &str) -> Option<String> {
    if raw.contains(':') {
        return ir_element_exists(ir, raw).then(|| raw.to_string());
    }
    if ir.action(raw).is_some() {
        return Some(format!("action:{raw}"));
    }
    if ir.tasks.iter().any(|task| task.task_id.as_str() == raw) {
        return Some(format!("task:{raw}"));
    }
    None
}

/// All element references covered by task decomposition (targets of `decomposes_to` traceability links).
fn decomposition_covered_elements(ir: &CanonicalIrPackage) -> Vec<String> {
    let mut covered = Vec::new();
    for link in &ir.trace_links {
        if link.link_type != "decomposes_to" {
            continue;
        }
        if link.source.kind() != Some(abe_ir::ElementRefKind::Task) {
            continue;
        }
        if !ir
            .tasks
            .iter()
            .any(|task| task.task_id.as_str() == link.source.id())
        {
            continue;
        }
        covered.push(link.target.as_str().to_string());
    }
    covered.sort();
    covered.dedup();
    covered
}

/// Whether an activity is covered by task decomposition (a task covers itself).
fn decomposition_covers(covered: &[String], element_ref: &str) -> bool {
    if element_ref.starts_with("task:") {
        return true;
    }
    covered.iter().any(|entry| entry == element_ref)
}

/// Read unmapped activities explicitly declared in the IR extension.
fn declared_unmapped_activities(ir: &CanonicalIrPackage) -> Vec<String> {
    ir.extensions
        .get(UNMAPPED_BPMN_ACTIVITIES_EXTENSION)
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// CV-005 -- SDL <-> Petri Net concurrency, synchronization, and resource consistency.
///
/// Assertions:
/// 1. **Concurrent states**: every IR state must have a corresponding place (`ir_element_ref = state:<id>`);
/// 2. **Synchronization conditions**: every arc of a transition must point to an existing place; if a transition declares
///    `ir_element_ref = transition:<id>`, it must consume the place of that IR transition's source state and
///    produce the place of its target state; a synchronization transition with multiple input places must carry an IR mapping;
/// 3. **Resource constraints**: non-read-only resources must have a mutual-exclusion place with capacity 1, otherwise concurrent writes conflict.
pub struct Cv005Rule;

impl CrossModelRule for Cv005Rule {
    fn rule_id(&self) -> &'static str {
        "CV-005"
    }

    fn description(&self) -> &'static str {
        "concurrent states, synchronisation conditions and resource constraints must agree between the SDL view and the Petri net"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let net = match input.petri {
            Some(net) => net,
            None => return Vec::new(),
        };

        let mut out = Vec::new();

        // 1. Concurrent state coverage
        for state in &input.ir.states {
            let expected = format!("state:{}", state.state_id);
            if !net
                .places
                .iter()
                .any(|place| place.ir_element_ref.as_deref() == Some(expected.as_str()))
            {
                out.push(
                    cross_model(
                        5,
                        format!(
                            "the Petri net has no place for the concurrent state `{}`",
                            state.state_id
                        ),
                    )
                    .element_ref(expected)
                    .remediation("regenerate the Petri projection from the validated IR")
                    .build(),
                );
                continue;
            }

            // Initial markings must agree with state kinds: only initial states may hold initial tokens
            let place = match net
                .places
                .iter()
                .find(|place| place.ir_element_ref.as_deref() == Some(expected.as_str()))
            {
                Some(place) => place,
                None => continue,
            };
            let should_hold_token = matches!(state.kind, abe_domain::StateKind::Initial);
            if should_hold_token && place.initial_tokens == 0 {
                out.push(
                    cross_model(
                        5,
                        format!(
                            "the place `{}` of the initial state `{}` carries no initial token",
                            place.place_id, state.state_id
                        ),
                    )
                    .element_ref(expected)
                    .element_ref(format!("place:{}", place.place_id))
                    .remediation("mark the initial state's place with one token")
                    .build(),
                );
            } else if !should_hold_token && place.initial_tokens > 0 {
                out.push(
                    cross_model(
                        5,
                        format!(
                            "the place `{}` of the non-initial state `{}` carries {} initial tokens, which injects unsynchronised concurrency",
                            place.place_id, state.state_id, place.initial_tokens
                        ),
                    )
                    .element_ref(expected)
                    .element_ref(format!("place:{}", place.place_id))
                    .remediation("remove the spurious initial marking")
                    .build(),
                );
            }
        }

        // 2. Synchronization conditions and arc integrity
        for transition in &net.transitions {
            let transition_ref = format!("transition:{}", transition.transition_id);
            for place_id in transition.consumes.iter().chain(transition.produces.iter()) {
                if !net.places.iter().any(|place| &place.place_id == place_id) {
                    out.push(
                        cross_model(
                            5,
                            format!(
                                "the Petri transition `{}` references the unknown place `{place_id}`",
                                transition.transition_id
                            ),
                        )
                        .element_ref(transition_ref.clone())
                        .element_ref(format!("place:{place_id}"))
                        .remediation("drop the dangling arc or regenerate the projection")
                        .build(),
                    );
                }
            }

            match &transition.ir_element_ref {
                Some(raw) => {
                    let ir_transition = input
                        .ir
                        .transitions
                        .iter()
                        .find(|candidate| raw == &format!("transition:{}", candidate.transition_id));
                    match ir_transition {
                        None => out.push(
                            cross_model(
                                5,
                                format!(
                                    "the Petri transition `{}` maps to `{raw}`, which is not a Canonical IR transition",
                                    transition.transition_id
                                ),
                            )
                            .element_ref(transition_ref.clone())
                            .element_ref(raw.clone())
                            .remediation("map the transition back to the IR transition it projects")
                            .build(),
                        ),
                        Some(ir_transition) => {
                            let source_place = place_id_for_element(
                                net,
                                &format!("state:{}", ir_transition.source_state),
                            );
                            let target_place = place_id_for_element(
                                net,
                                &format!("state:{}", ir_transition.target_state),
                            );
                            let consumes_source = source_place
                                .as_deref()
                                .is_some_and(|place| transition.consumes.iter().any(|c| c == place));
                            let produces_target = target_place
                                .as_deref()
                                .is_some_and(|place| transition.produces.iter().any(|p| p == place));
                            if !consumes_source || !produces_target {
                                out.push(
                                    cross_model(
                                        5,
                                        format!(
                                            "the Petri transition `{}` does not consume the place of `{}` or produce the place of `{}`",
                                            transition.transition_id,
                                            ir_transition.source_state,
                                            ir_transition.target_state
                                        ),
                                    )
                                    .element_ref(transition_ref.clone())
                                    .element_ref(format!("state:{}", ir_transition.source_state))
                                    .element_ref(format!("state:{}", ir_transition.target_state))
                                    .remediation(
                                        "align the arcs with the IR transition source and target states",
                                    )
                                    .build(),
                                );
                            }
                        }
                    }
                }
                None if transition.consumes.len() > 1 => out.push(
                    cross_model(
                        5,
                        format!(
                            "the synchronising Petri transition `{}` has no IR mapping, so its join condition is undefined",
                            transition.transition_id
                        ),
                    )
                    .element_ref(transition_ref)
                    .remediation("map the synchronising transition or declare its condition in the IR")
                    .build(),
                ),
                None => {}
            }
        }

        // 3. Resource constraints: non-read-only resources must have a mutual-exclusion place with capacity 1
        for resource in input.ir.resources.iter().filter(|r| !r.read_only) {
            let expected = format!("resource:{}", resource.resource_id);
            match net
                .places
                .iter()
                .find(|place| place.ir_element_ref.as_deref() == Some(expected.as_str()))
            {
                None => out.push(
                    cross_model(
                        5,
                        format!(
                            "the mutable resource `{}` has no mutual-exclusion place in the Petri net",
                            resource.resource_id
                        ),
                    )
                    .element_ref(expected)
                    .remediation("add a capacity-one place for the mutable resource")
                    .build(),
                ),
                Some(place) if place.initial_tokens > 1 => out.push(
                    cross_model(
                        5,
                        format!(
                            "the place `{}` of the mutable resource `{}` allows {} concurrent holders",
                            place.place_id, resource.resource_id, place.initial_tokens
                        ),
                    )
                    .element_ref(expected)
                    .element_ref(format!("place:{}", place.place_id))
                    .remediation("reduce the initial marking to a single token")
                    .build(),
                ),
                Some(_) => {}
            }
        }

        out
    }
}

/// Find the place identifier mapped to a given IR element reference.
fn place_id_for_element(net: &PetriView, element_ref: &str) -> Option<String> {
    net.places
        .iter()
        .find(|place| place.ir_element_ref.as_deref() == Some(element_ref))
        .map(|place| place.place_id.clone())
}

/// CV-006 -- IR <-> DMN / Policy decision consistency.
///
/// Assertions:
/// 1. The action referenced by a decision rule must exist in the IR, and the result must be `allow` / `deny`;
/// 2. When allowing (`allow`) an action, the rule must declare all of that action's capability requirements,
///    otherwise the authorization scope is silently widened;
/// 3. When allowing an action, the rule must explicitly acknowledge any `prohibition` that constrains that action
///    (the decision result must not violate behavior constraints).
pub struct Cv006Rule;

impl CrossModelRule for Cv006Rule {
    fn rule_id(&self) -> &'static str {
        "CV-006"
    }

    fn description(&self) -> &'static str {
        "decision results must not violate behaviour constraints or authorisation requirements"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let decision = match input.decision {
            Some(decision) => decision,
            None => return Vec::new(),
        };

        let mut out = Vec::new();

        for rule in &decision.rules {
            let decision_ref = format!("decision:{}", rule.rule_id);
            if !matches!(rule.outcome.as_str(), "allow" | "deny") {
                out.push(
                    cross_model(
                        6,
                        format!(
                            "the decision rule `{}` has the unrecognised outcome `{}`",
                            rule.rule_id, rule.outcome
                        ),
                    )
                    .element_ref(decision_ref.clone())
                    .remediation("use one of the outcomes `allow` / `deny`")
                    .build(),
                );
                continue;
            }

            let action_id = match &rule.action_ref {
                Some(action_id) => action_id,
                None => continue,
            };
            let action = match input.ir.action(action_id) {
                Some(action) => action,
                None => {
                    out.push(
                        cross_model(
                            6,
                            format!(
                                "the decision rule `{}` refers to the action `{action_id}`, which the IR does not define",
                                rule.rule_id
                            ),
                        )
                        .element_ref(decision_ref)
                        .element_ref(format!("action:{action_id}"))
                        .remediation("correct the decision table or add the action to the IR")
                        .build(),
                    );
                    continue;
                }
            };

            if rule.outcome != "allow" {
                continue;
            }

            for required in &action.capability_requirements {
                if rule.capability.as_deref() != Some(required.as_str()) {
                    out.push(
                        cross_model(
                            6,
                            format!(
                                "the decision rule `{}` allows `{action_id}` without the required capability `{}`",
                                rule.rule_id, required
                            ),
                        )
                        .element_ref(format!("action:{action_id}"))
                        .element_ref(decision_ref.clone())
                        .remediation("declare the capability in the decision rule")
                        .build(),
                    );
                }
            }

            for constraint in input.ir.constraints.iter().filter(|constraint| {
                constraint.constraint_type == "prohibition"
                    && expression_mentions(&constraint.expression, action_id)
            }) {
                if !rule
                    .constraint_refs
                    .iter()
                    .any(|reference| reference == constraint.constraint_id.as_str())
                {
                    out.push(
                        cross_model(
                            6,
                            format!(
                                "the decision rule `{}` allows `{action_id}` but does not acknowledge the prohibition `{}`",
                                rule.rule_id, constraint.constraint_id
                            ),
                        )
                        .element_ref(format!("constraint:{}", constraint.constraint_id))
                        .element_ref(format!("action:{action_id}"))
                        .element_ref(decision_ref.clone())
                        .remediation(
                            "reference the prohibition in the decision rule, or revisit the decision",
                        )
                        .build(),
                    );
                }
            }
        }

        out
    }
}

/// Whether a controlled expression text mentions a given identifier (matched on identifier boundaries).
fn expression_mentions(expression: &str, identifier: &str) -> bool {
    expression
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
        .any(|token| token == identifier)
}

/// CV-007 -- IR <-> TLA+ traceability mapping.
///
/// Assertions:
/// 1. The module must record the source IR digest and agree with the current IR (view and criterion in sync);
/// 2. The module must retain the `Init` / `Next` skeleton;
/// 3. Every IR state must appear in the `States` set, every IR transition must appear in
///    the `Actions` set, and each transition invariant must be traceable in the module.
///
/// This rule does **not** judge the TLC verification verdict; when the tool is unavailable it is represented as `UNKNOWN`,
/// and must not be mapped to a pass by this rule.
pub struct Cv007Rule;

impl CrossModelRule for Cv007Rule {
    fn rule_id(&self) -> &'static str {
        "CV-007"
    }

    fn description(&self) -> &'static str {
        "state variables, actions and invariants must be traceable between the IR and the TLA+ module"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let view = match input.tla {
            Some(view) => view,
            None => return Vec::new(),
        };

        let module = view.module.as_str();
        let package_ref = format!("package:{}", input.ir.package_id);
        let mut out = Vec::new();

        if !module.contains(input.ir.digest().as_str()) {
            out.push(
                cross_model(
                    7,
                    format!(
                        "the TLA+ module `{}` does not record the source IR digest, so it cannot be traced to the Canonical IR",
                        view.projection_id
                    ),
                )
                .element_ref(package_ref.clone())
                .remediation("regenerate the TLA+ projection from the current IR")
                .build(),
            );
        }

        if !module.contains("Init ==") || !module.contains("Next ==") {
            out.push(
                cross_model(
                    7,
                    format!(
                        "the TLA+ module `{}` is missing the Init / Next skeleton",
                        view.projection_id
                    ),
                )
                .element_ref(package_ref.clone())
                .remediation("regenerate the TLA+ projection")
                .build(),
            );
        }

        let states = tla_set_members(module, "States");
        for state in &input.ir.states {
            if !states
                .iter()
                .any(|member| member == state.state_id.as_str())
            {
                out.push(
                    cross_model(
                        7,
                        format!(
                            "the TLA+ module does not map the IR state `{}` to a state value",
                            state.state_id
                        ),
                    )
                    .element_ref(format!("state:{}", state.state_id))
                    .remediation("regenerate the TLA+ projection from the current IR")
                    .build(),
                );
            }
        }

        let actions = tla_set_members(module, "Actions");
        for transition in &input.ir.transitions {
            if !actions
                .iter()
                .any(|member| member == transition.transition_id.as_str())
            {
                out.push(
                    cross_model(
                        7,
                        format!(
                            "the TLA+ module does not map the IR transition `{}` to an action",
                            transition.transition_id
                        ),
                    )
                    .element_ref(format!("transition:{}", transition.transition_id))
                    .remediation("regenerate the TLA+ projection from the current IR")
                    .build(),
                );
            }
            for invariant in &transition.invariants {
                if !module.contains(invariant.as_str()) {
                    out.push(
                        cross_model(
                            7,
                            format!(
                                "the invariant `{invariant}` of the transition `{}` is not traceable in the TLA+ module",
                                transition.transition_id
                            ),
                        )
                        .element_ref(format!("transition:{}", transition.transition_id))
                        .remediation("project the invariant into the TLA+ module")
                        .build(),
                    );
                }
            }
        }

        out
    }
}

/// CV-008 -- IR <-> UPPAAL timing-constraint mapping.
///
/// Assertions:
/// 1. Every action declaring a timeout policy must have a clock mapped to it, with matching upper bounds;
/// 2. Every time-triggered (`TransitionTrigger::Timeout`) transition must have a clock mapped to it;
/// 3. Clock assumptions must be explicitly declared (explaining clock granularity, monotonicity, and drift);
/// 4. IR elements referenced by clocks must exist, and the same element must not be mapped more than once.
pub struct Cv008Rule;

impl CrossModelRule for Cv008Rule {
    fn rule_id(&self) -> &'static str {
        "CV-008"
    }

    fn description(&self) -> &'static str {
        "timing constraints must be mapped completely and clock assumptions must be explicit"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let view = match input.uppaal {
            Some(view) => view,
            None => return Vec::new(),
        };

        let mut out = Vec::new();

        for clock in &view.clocks {
            let element_ref = clock.ir_element_ref.as_str();
            if !ir_element_exists(input.ir, element_ref) {
                out.push(
                    cross_model(
                        8,
                        format!(
                            "the clock `{}` refers to `{element_ref}`, which does not exist in the Canonical IR",
                            clock.clock_id
                        ),
                    )
                    .element_ref(element_ref.to_string())
                    .element_ref(format!("clock:{}", clock.clock_id))
                    .remediation("correct the clock mapping or regenerate the model")
                    .build(),
                );
            }
            if clock.assumption.trim().is_empty() {
                out.push(
                    cross_model(
                        8,
                        format!(
                            "the clock `{}` declares no clock assumption, so its semantics are undefined",
                            clock.clock_id
                        ),
                    )
                    .element_ref(element_ref.to_string())
                    .element_ref(format!("clock:{}", clock.clock_id))
                    .remediation(
                        "declare the clock granularity, monotonicity and drift assumption",
                    )
                    .build(),
                );
            }
            let duplicates = view
                .clocks
                .iter()
                .filter(|other| other.ir_element_ref == clock.ir_element_ref)
                .count();
            if duplicates > 1 {
                out.push(
                    cross_model(
                        8,
                        format!(
                            "the element `{element_ref}` is mapped to {duplicates} clocks, so its timing constraint is ambiguous"
                        ),
                    )
                    .element_ref(element_ref.to_string())
                    .element_ref(format!("clock:{}", clock.clock_id))
                    .remediation("keep exactly one clock binding per timed element")
                    .build(),
                );
            }
        }

        for action in &input.ir.actions {
            let Some(policy) = &action.timeout_policy else {
                continue;
            };
            let element_ref = format!("action:{}", action.action_id);
            match view
                .clocks
                .iter()
                .find(|clock| clock.ir_element_ref == element_ref)
            {
                None => out.push(
                    cross_model(
                        8,
                        format!(
                            "the timeout of the action `{}` has no clock in the UPPAAL model",
                            action.action_id
                        ),
                    )
                    .element_ref(element_ref)
                    .remediation("map the timeout to a clock with the same bound")
                    .build(),
                ),
                Some(clock) if clock.bound_ms != policy.timeout_ms => out.push(
                    cross_model(
                        8,
                        format!(
                            "the clock `{}` bounds `{}` at {} ms but the IR timeout is {} ms",
                            clock.clock_id, action.action_id, clock.bound_ms, policy.timeout_ms
                        ),
                    )
                    .element_ref(element_ref)
                    .element_ref(format!("clock:{}", clock.clock_id))
                    .remediation("align the clock bound with the IR timeout policy")
                    .build(),
                ),
                Some(_) => {}
            }
        }

        for transition in &input.ir.transitions {
            if transition.trigger != TransitionTrigger::Timeout {
                continue;
            }
            let element_ref = format!("transition:{}", transition.transition_id);
            if !view
                .clocks
                .iter()
                .any(|clock| clock.ir_element_ref == element_ref)
            {
                out.push(
                    cross_model(
                        8,
                        format!(
                            "the time-triggered transition `{}` has no clock in the UPPAAL model",
                            transition.transition_id
                        ),
                    )
                    .element_ref(element_ref)
                    .remediation("map the time-triggered transition to an explicit clock")
                    .build(),
                );
            }
        }

        out
    }
}

/// CV-010 -- Runtime <-> Evidence event linkage and evidence quality.
///
/// Assertions:
/// 1. Every `required_for_completion` evidence requirement must have an **acceptable** evidence envelope:
///    matching type, traceable provenance, satisfied integrity, a trust level no lower than required, verification status of
///    `Verified`, and complete linkage to runtime events;
/// 2. IR elements referenced by runtime events must exist (a dangling link is a broken link).
///
/// Missing evidence does **not** produce a "pass": unmet mandatory evidence necessarily produces an Error-level diagnostic.
pub struct Cv010Rule;

impl CrossModelRule for Cv010Rule {
    fn rule_id(&self) -> &'static str {
        "CV-010"
    }

    fn description(&self) -> &'static str {
        "runtime events and evidence must be correlated, and evidence must satisfy provenance, integrity and trust requirements"
    }

    fn check(&self, input: &CrossModelInput<'_>) -> Vec<Diagnostic> {
        let mut out = Vec::new();

        for event in input.events {
            for element_ref in event.behavior_element_refs {
                if !ir_element_exists(input.ir, element_ref) {
                    out.push(
                        cross_model(
                            10,
                            format!(
                                "the runtime event `{}` references `{element_ref}`, which does not exist in the Canonical IR",
                                event.event_id
                            ),
                        )
                        .element_ref(format!("event:{}", event.event_id))
                        .element_ref(element_ref.clone())
                        .remediation("correct the event correlation or drop the stale reference")
                        .build(),
                    );
                }
            }
        }

        for requirement in input
            .ir
            .evidence_requirements
            .iter()
            .filter(|requirement| requirement.required_for_completion)
        {
            let requirement_ref = format!("evidence:{}", requirement.evidence_requirement_id);
            let evidence_type = match EvidenceType::parse(&requirement.evidence_type) {
                Some(evidence_type) => evidence_type,
                None => {
                    out.push(
                        cross_model(
                            10,
                            format!(
                                "the evidence requirement `{}` declares the unknown evidence type `{}`",
                                requirement.evidence_requirement_id, requirement.evidence_type
                            ),
                        )
                        .element_ref(requirement_ref)
                        .remediation("declare a supported evidence type in the IR")
                        .build(),
                    );
                    continue;
                }
            };
            let required_trust = match TrustLevel::parse(&requirement.trust_level) {
                Some(level) => level,
                None => {
                    out.push(
                        cross_model(
                            10,
                            format!(
                                "the evidence requirement `{}` declares the unknown trust level `{}`",
                                requirement.evidence_requirement_id, requirement.trust_level
                            ),
                        )
                        .element_ref(requirement_ref)
                        .remediation("declare a supported trust level in the IR")
                        .build(),
                    );
                    continue;
                }
            };
            if !matches!(requirement.integrity_requirement.as_str(), "" | "sha256") {
                out.push(
                    cross_model(
                        10,
                        format!(
                            "the evidence requirement `{}` declares the unsupported integrity requirement `{}`",
                            requirement.evidence_requirement_id, requirement.integrity_requirement
                        ),
                    )
                    .element_ref(requirement_ref)
                    .remediation("declare a supported integrity requirement (sha256)")
                    .build(),
                );
                continue;
            }

            let mut rejection: Option<&'static str> = None;
            let mut satisfied = false;
            for envelope in input
                .evidence
                .iter()
                .filter(|envelope| envelope.evidence_type == evidence_type)
            {
                match evidence_rejection(
                    envelope,
                    required_trust,
                    &requirement.integrity_requirement,
                    input.events,
                ) {
                    None => {
                        satisfied = true;
                        break;
                    }
                    Some(reason) => rejection = rejection.or(Some(reason)),
                }
            }

            if !satisfied {
                let message = match rejection {
                    Some(reason) => format!(
                        "the required evidence `{}` has no acceptable envelope: {reason}",
                        requirement.evidence_requirement_id
                    ),
                    None => format!(
                        "the required evidence `{}` of type `{}` is missing",
                        requirement.evidence_requirement_id, requirement.evidence_type
                    ),
                };
                out.push(
                    cross_model(10, message)
                        .element_ref(requirement_ref)
                        .remediation(
                            "collect the missing evidence from a trusted source and correlate it with the execution",
                        )
                        .build(),
                );
            }
        }

        out
    }
}

/// Reason why an evidence envelope is unacceptable; `None` means the requirement is satisfied.
fn evidence_rejection(
    envelope: &EvidenceEnvelope,
    required_trust: TrustLevel,
    integrity_requirement: &str,
    events: &[EventRef<'_>],
) -> Option<&'static str> {
    if envelope.correlation_id.trim().is_empty()
        || !events.iter().any(|event| {
            event.event_id == envelope.correlation_id
                || event
                    .behavior_element_refs
                    .iter()
                    .any(|reference| envelope.behavior_element_refs.contains(reference))
        })
    {
        return Some("the envelope is not correlated with any runtime event");
    }
    if envelope.source_ref.trim().is_empty() {
        return Some("the envelope has no provenance reference");
    }
    if !producer_is_acceptable(envelope.evidence_type, envelope.producer_kind) {
        return Some("the producer kind is not acceptable for this evidence type");
    }
    if envelope.payload_ref.trim().is_empty() {
        return Some("the envelope has no payload reference");
    }
    if !integrity_satisfied(integrity_requirement, envelope.integrity_digest.as_str()) {
        return Some("the integrity digest does not satisfy the declared requirement");
    }
    if envelope.verification_status != VerificationStatus::Verified {
        return Some("the envelope is not verified");
    }
    // Trust level is determined by policy and must not be self-declared by the envelope (ABE-ENG-001 §11)
    let effective_trust = TrustPolicy::evaluate(
        envelope.producer_kind,
        envelope.evidence_type,
        envelope.verification_status,
    );
    if envelope.trust_level > effective_trust {
        return Some("the declared trust level exceeds what the trust policy grants");
    }
    if effective_trust < required_trust {
        return Some("the trust level is below the declared requirement");
    }
    None
}

/// Whether the producer category is compatible with the evidence type (an Agent's self-report can only serve as self-reported evidence).
fn producer_is_acceptable(evidence_type: EvidenceType, producer: ProducerKind) -> bool {
    match evidence_type {
        EvidenceType::AgentSelfReport => true,
        EvidenceType::RuntimeObservation => matches!(
            producer,
            ProducerKind::Runtime
                | ProducerKind::ExternalSystem
                | ProducerKind::Human
                | ProducerKind::TestHarness
        ),
        EvidenceType::ToolResult => matches!(
            producer,
            ProducerKind::Tool | ProducerKind::ExternalSystem | ProducerKind::TestHarness
        ),
        EvidenceType::ExternalConfirmation => matches!(
            producer,
            ProducerKind::ExternalSystem | ProducerKind::Human | ProducerKind::TestHarness
        ),
        EvidenceType::HumanApproval => matches!(producer, ProducerKind::Human),
        EvidenceType::TestResult => matches!(producer, ProducerKind::TestHarness),
    }
}

/// Whether the integrity digest satisfies the required integrity policy.
fn integrity_satisfied(integrity_requirement: &str, digest: &str) -> bool {
    match integrity_requirement {
        "sha256" => digest.len() == 64 && digest.chars().all(|ch| ch.is_ascii_hexdigit()),
        _ => !digest.trim().is_empty(),
    }
}

/// Determine whether an IR transition is triggered by a given message.
pub fn ir_transition_triggers_message(transition: &BehaviorTransition, message: &Message) -> bool {
    match &transition.trigger {
        TransitionTrigger::Message(reference) => {
            reference.id() == message.message_id.as_str() || reference.id() == message.name
        }
        TransitionTrigger::Event(name) => name == &message.name,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abe_core::StableId;
    use abe_domain::{Actor, ActorKind, BehaviorState, MessageDirection, StateKind};
    use std::collections::BTreeMap;

    fn ir_with_message() -> CanonicalIrPackage {
        CanonicalIrPackage {
            package_id: StableId::new("pkg:x").unwrap(),
            schema_version: abe_core::Version::new(0, 1, 0),
            behavior_version: abe_core::Version::new(0, 1, 0),
            project_id: StableId::new("project:x").unwrap(),
            agent_definition: abe_domain::AgentDefinition::new(
                StableId::new("agent:x").unwrap(),
                "X",
                abe_domain::AgentKind::SimpleTool,
                "0.1.0",
            ),
            requirements: Vec::new(),
            actors: vec![
                Actor::new(StableId::new("agent").unwrap(), "Agent", ActorKind::Agent),
                Actor::new(StableId::new("tool").unwrap(), "Tool", ActorKind::Tool),
            ],
            goals: Vec::new(),
            tasks: Vec::new(),
            actions: Vec::new(),
            states: vec![BehaviorState {
                state_id: StableId::new("WAITING_TOOL").unwrap(),
                name: "WAITING_TOOL".into(),
                kind: StateKind::Waiting,
                requirement_refs: Vec::new(),
            }],
            transitions: Vec::new(),
            interactions: Vec::new(),
            workflows: Vec::new(),
            constraints: Vec::new(),
            evidence_requirements: Vec::new(),
            resources: Vec::new(),
            messages: vec![Message {
                message_id: StableId::new("TOOL_RESULT").unwrap(),
                sender_ref: StableId::new("tool").unwrap(),
                receiver_ref: StableId::new("agent").unwrap(),
                direction: MessageDirection::Receive,
                name: "TOOL_RESULT".into(),
                payload_ref: None,
                state_ref: Some(StableId::new("WAITING_TOOL").unwrap()),
            }],
            trace_links: Vec::new(),
            extensions: BTreeMap::new(),
        }
    }

    #[test]
    fn cv_004_reports_unenabled_response() {
        let ir = ir_with_message();
        let sdl = abe_model::ModelAst::default(); // empty SDL: no transitions
        let input = CrossModelInput {
            ir: &ir,
            msc: None,
            sdl: Some(&sdl),
            bpmn: None,
            contract: None,
            evidence: &[],
            events: &[],
            petri: None,
            decision: None,
            tla: None,
            uppaal: None,
        };
        let diagnostics = Cv004Rule.check(&input);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code.to_string(), "ABE-CROSS-004");
        assert_eq!(
            diagnostics[0].message,
            "MSC response is not enabled by the current SDL state"
        );
        assert!(diagnostics[0]
            .element_refs
            .contains(&"state:WAITING_TOOL".to_string()));
        assert!(diagnostics[0]
            .element_refs
            .contains(&"message:TOOL_RESULT".to_string()));
    }
}

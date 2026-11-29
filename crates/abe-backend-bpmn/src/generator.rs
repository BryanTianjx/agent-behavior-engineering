//! BPMN 2.0 XML subset generator.
//!
//! Shape of the generated artifact (the `abe` namespace is an extension of this backend, not part of the BPMN standard):
//!
//! - One flow node per IR state: `<startEvent>` (`INITIAL`), `<endEvent>`
//!   (three terminal states), `<intermediateCatchEvent>` (`NORMAL` / `WAITING`),
//!   node identifier `State_<id>`, `<abe:irElementRef kind="state" id stateKind>` records
//!   the IR state identifier and kind;
//! - One `<task>` per IR action (activity catalog), `<abe:irElementRef kind="action" id>`;
//! - One `<sequenceFlow>` per IR transition (**all** transitions, not only those declared by workflows),
//!   endpoints are the flow nodes of the source / target states, `name` carries the triggering event,
//!   `<abe:irTransition id sourceState targetState actionRefs>` records the transition identifier,
//!   IR state endpoints and action references; the guard is carried by a standard `<conditionExpression>`.
//!
//! Therefore the "sequence flow graph" equals the IR state transition graph, not an
//! approximation heuristically derived from action ordering (ABE-CV-02-FU gaps 8 / 9 / 10).

use abe_core::{FeatureSet, StableId};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_domain::StateKind;
use abe_ir::CanonicalIrPackage;
use abe_model::{
    BackendCapability, BackendDescriptor, BackendOptions, CapabilityReport, GeneratedArtifact,
    ModelBackend, ModelDocument, ParseOptions, ValidationReport,
};

use crate::parser::parse_bpmn;

/// The BPMN subset version frozen and supported by this backend.
pub const BPMN_SUBSET_VERSION: &str = "0.1.0";

/// The identifier prefix for state flow nodes (the parser uses this to fall back to "endpoint is state").
pub const STATE_NODE_PREFIX: &str = "State_";

/// BPMN Backend.
#[derive(Clone, Debug, Default)]
pub struct BpmnBackend;

impl BpmnBackend {
    /// Constructs the backend.
    pub fn new() -> Self {
        Self
    }

    fn descriptor_inner(&self) -> BackendDescriptor {
        BackendDescriptor {
            backend_id: "bpmn".to_string(),
            backend_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_language_version: BPMN_SUBSET_VERSION.to_string(),
            // States are carried by flow nodes and transitions by sequence flows, so `states` is also a supported feature.
            //
            // Convention for `workflows` (QA-R2-004): this backend projects **all** IR transitions into
            // sequence flows (without filtering by workflow), so "transitions referenced by workflows" are not lost; however,
            // the grouping membership of `workflows[]` itself (workflow identifier / name / `action_refs` /
            // `transition_refs` grouping) is carried in neither the generated artifact nor `ModelAst`, so it must be
            // declared verbatim in `known_semantic_losses`; declaring only action ordering is insufficient.
            supported_ir_features: FeatureSet::from_iter_str([
                "states",
                "workflows",
                "actions",
                "transitions",
            ]),
            unsupported_features: FeatureSet::from_iter_str(["timing", "htn", "dmn"]),
            mapping_types: vec!["projection".to_string()],
            capabilities: vec![
                BackendCapability::Generate,
                BackendCapability::Parse,
                BackendCapability::RoundTrip,
            ],
            external_tool: None,
            external_tool_version: None,
            execution_mode: "in_process".to_string(),
            resource_limits: "input limited to 8 MiB and nesting depth 32".to_string(),
            supports_diagnostic_locations: true,
            determinism: "deterministic".to_string(),
            known_semantic_losses: vec![
                // Transition guards and action references are carried by extension elements, but "action ordering" is not something BPMN
                // sequence flows express: tasks form an activity catalog and are not ordered by workflow (the remaining part
                // of gaps 9 / 10, declared explicitly).
                "BPMN tasks are not wired by sequence flows: IR workflow action ordering is not represented"
                    .to_string(),
                // QA-R2-004: `workflows` is still declared as a supported feature (all transitions are projected), but workflow
                // grouping membership is carried in neither the generated artifact nor `ModelAst` (which has only states / transitions /
                // messages / participants), so it must be declared verbatim.
                "IR workflow membership (`workflows[].transition_refs`) is not represented in the BPMN subset"
                    .to_string(),
                "compensation and timer events are out of subset scope".to_string(),
            ],
        }
    }
}

impl ModelBackend for BpmnBackend {
    fn descriptor(&self) -> BackendDescriptor {
        self.descriptor_inner()
    }

    fn check_capabilities(&self, ir: &CanonicalIrPackage) -> CapabilityReport {
        let descriptor = self.descriptor_inner();
        let mut used = FeatureSet::new();
        if !ir.workflows.is_empty() {
            used.insert("workflows");
        }
        if !ir.actions.is_empty() {
            used.insert("actions");
        }
        if !ir.states.is_empty() {
            used.insert("states");
        }
        if !ir.transitions.is_empty() {
            used.insert("transitions");
        }
        let missing = descriptor.supported_ir_features.missing_from(&used);
        let mut diagnostics = Vec::new();
        for feature in &missing {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Mapping, 1),
                    format!("BPMN backend does not support IR feature `{feature}`"),
                )
                .build(),
            );
        }
        CapabilityReport {
            supported: missing.is_empty(),
            missing_features: missing.into_iter().map(String::from).collect(),
            diagnostics,
        }
    }

    fn generate(
        &self,
        ir: &CanonicalIrPackage,
        options: &BackendOptions,
    ) -> Result<GeneratedArtifact, Vec<Diagnostic>> {
        let diagnostics: Vec<abe_diagnostics::Diagnostic> = Vec::new();
        let mut xml = String::new();
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        xml.push_str(&format!(
            "<!-- BPMN generated by abe-backend-bpmn/{} subset {} -->\n",
            env!("CARGO_PKG_VERSION"),
            BPMN_SUBSET_VERSION
        ));
        // The abe namespace must be declared, otherwise <abe:irElementRef> is not valid XML
        xml.push_str("<definitions xmlns=\"http://www.omg.org/spec/BPMN/20100524/MODEL\" ");
        xml.push_str("xmlns:abe=\"https://abe.dev/bpmn/extension\" ");
        xml.push_str(&format!(
            "id=\"Definitions_{}\" targetNamespace=\"https://abe.dev/bpmn\">\n",
            ir.project_id.local_part()
        ));
        xml.push_str("  <process id=\"Process_ABE\" isExecutable=\"false\">\n");

        // State nodes: one flow node per IR state; sequence flow endpoints need no inference.
        for state in &ir.states {
            let element = match state.kind {
                StateKind::Initial => "startEvent",
                StateKind::TerminalSuccess
                | StateKind::TerminalFailure
                | StateKind::TerminalCancelled => "endEvent",
                StateKind::Normal | StateKind::Waiting => "intermediateCatchEvent",
            };
            xml.push_str(&format!(
                "    <{element} id=\"{}{}\" name=\"{}\">\n",
                STATE_NODE_PREFIX,
                state.state_id,
                escape_xml(&state.name)
            ));
            xml.push_str(&format!(
                "      <extensionElements><abe:irElementRef kind=\"state\" id=\"{}\" stateKind=\"{}\"/></extensionElements>\n",
                state.state_id,
                state_kind_token(state.kind)
            ));
            xml.push_str(&format!("    </{element}>\n"));
        }

        // Activity nodes: one task per action (activity catalog, not ordered by workflow).
        for action in &ir.actions {
            xml.push_str(&format!(
                "    <task id=\"Task_{}\" name=\"{}\">\n",
                action.action_id,
                escape_xml(&action.name)
            ));
            xml.push_str(&format!(
                "      <extensionElements><abe:irElementRef kind=\"action\" id=\"{}\"/></extensionElements>\n",
                action.action_id
            ));
            xml.push_str("    </task>\n");
        }

        // Sequence flows: **all** IR transitions (not filtered by `workflows[].transition_refs`),
        // endpoints = flow nodes of the source / target states; semantic content is placed in abe extensions.
        for (index, transition) in ir.transitions.iter().enumerate() {
            let action_refs: Vec<&str> = transition
                .action_refs
                .iter()
                .map(|action_ref| action_ref.id())
                .collect();
            let action_attr = if action_refs.is_empty() {
                String::new()
            } else {
                format!(" actionRefs=\"{}\"", escape_xml(&action_refs.join(",")))
            };

            xml.push_str(&format!(
                "    <sequenceFlow id=\"Flow_{}\" sourceRef=\"{prefix}{}\" targetRef=\"{prefix}{}\" name=\"{}\">\n",
                index + 1,
                transition.source_state,
                transition.target_state,
                escape_xml(transition.trigger.name()),
                prefix = STATE_NODE_PREFIX
            ));
            xml.push_str(&format!(
                "      <extensionElements><abe:irTransition id=\"{}\" sourceState=\"{}\" targetState=\"{}\"{action_attr}/></extensionElements>\n",
                transition.transition_id, transition.source_state, transition.target_state
            ));
            if let Some(guard) = &transition.guard {
                xml.push_str(&format!(
                    "      <conditionExpression>{}</conditionExpression>\n",
                    escape_xml(guard.as_str())
                ));
            }
            xml.push_str("    </sequenceFlow>\n");
        }

        xml.push_str("  </process>\n");
        xml.push_str("</definitions>\n");

        let target = options
            .target_name
            .clone()
            .unwrap_or_else(|| format!("{}.bpmn", ir.project_id.local_part()));

        let artifact = abe_model::ModelArtifact::new(
            StableId::new(format!("artifact:bpmn:{target}")).unwrap(),
            abe_model::ModelArtifactKind::Bpmn,
            "bpmn",
            env!("CARGO_PKG_VERSION"),
            xml,
            ir.digest(),
            "0.1.0",
        );

        Ok(GeneratedArtifact {
            artifact,
            diagnostics,
        })
    }

    fn parse(
        &self,
        input: &abe_model::ModelArtifact,
        _options: &ParseOptions,
    ) -> Result<ModelDocument, Vec<Diagnostic>> {
        parse_bpmn(&input.content)
    }

    fn validate(&self, model: &ModelDocument) -> Result<ValidationReport, Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        if model.ast.messages.is_empty() {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Mapping, 5),
                    "the BPMN document contains no parsed activity references".to_string(),
                )
                .build(),
            );
        }
        let passed = !diagnostics.iter().any(|d| d.is_blocking());
        Ok(ValidationReport {
            passed,
            diagnostics,
        })
    }
}

/// Vocabulary mapping IR state kinds → extension attributes (symmetric with the parser).
fn state_kind_token(kind: StateKind) -> &'static str {
    match kind {
        StateKind::Initial => "initial",
        StateKind::Normal => "normal",
        StateKind::Waiting => "waiting",
        StateKind::TerminalSuccess => "terminal_success",
        StateKind::TerminalFailure => "terminal_failure",
        StateKind::TerminalCancelled => "terminal_cancelled",
    }
}

/// XML escaping (shared by attribute values and text nodes).
fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

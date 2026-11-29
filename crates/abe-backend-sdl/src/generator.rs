//! SDL subset generator.
//!
//! # Subset language version (`SDL_SUBSET_VERSION = 0.2.0`)
//!
//! The writer **always** produces the 0.2.0 form: every transition line carries the IR transition identifier
//! (`transition <TR-ID> <SOURCE> -> <TARGET> : <TRIGGER> [<effects>];`).
//! The identifier token is a mandatory grammar element and is therefore **not** read-side interchangeable with the 0.1.0 form
//! (`transition <SOURCE> -> <TARGET> : <TRIGGER> [<effects>];`):
//! the 0.1.0-era reader (`2a15b37`'s `SdlBackend::parse`) parsing 0.2.0 output
//! returns `Err` + 8 Parse errors (`invalid SDL transition identifier`) — an **explicit rejection**,
//! not a silent misreading and not an ignoring of it. Therefore grammar changes must be reflected as version number changes (QA-R2-003).
//!
//! The reader (`crate::parser`) accepts both the 0.1.0 and 0.2.0 forms: the node identifier of the old form
//! degrades to `transition:unnamed` (multiple transitions share one identifier). This is **read-side** backward compatibility
//! and does not change the fact that "new output needs a new reader".

use abe_core::{FeatureSet, StableId};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;
use abe_model::{
    BackendCapability, BackendDescriptor, BackendOptions, CapabilityReport, GeneratedArtifact,
    ModelBackend, ModelDocument, ParseOptions, ValidationReport,
};

/// The SDL subset version frozen and supported by this backend.
///
/// 0.1.0 → 0.2.0: transition lines gain a **mandatory** IR transition identifier token
/// (`transition <TR-ID> …`), which a reader of the 0.1.0 form cannot parse correctly.
pub const SDL_SUBSET_VERSION: &str = "0.2.0";

/// SDL Backend.
#[derive(Clone, Debug, Default)]
pub struct SdlBackend;

impl SdlBackend {
    /// Constructs the backend.
    pub fn new() -> Self {
        Self
    }

    fn descriptor_inner(&self) -> BackendDescriptor {
        BackendDescriptor {
            backend_id: "sdl".to_string(),
            backend_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_language_version: SDL_SUBSET_VERSION.to_string(),
            supported_ir_features: FeatureSet::from_iter_str(["states", "transitions", "actions"]),
            unsupported_features: FeatureSet::from_iter_str(["timing", "htn", "bpmn"]),
            mapping_types: vec!["projection".to_string()],
            // `RoundTrip` follows the same convention as MSC / BPMN: this backend supports
            // generate → parse equivalence on its own declared subset (ABE-CV-02-FU gap 7).
            capabilities: vec![
                BackendCapability::Generate,
                BackendCapability::Parse,
                BackendCapability::RoundTrip,
            ],
            external_tool: Some("opengeode".to_string()),
            // The R1.0 SDL backend is a pure Rust subset implementation (execution_mode = "in_process"),
            // does not invoke OpenGEODE and has no registered version; this must be None,
            // and a literal must not be used to impersonate a locked external tool version (ABE-ENG-001 §4, §11).
            // Only when integrating an external tool should this read tools/opengeode/tool.lock.json (see that directory's README).
            external_tool_version: None,
            execution_mode: "in_process".to_string(),
            resource_limits: "input limited to 8 MiB and nesting depth 32".to_string(),
            supports_diagnostic_locations: true,
            determinism: "deterministic".to_string(),
            known_semantic_losses: vec![
                "SDL carries state identifiers only: state display names are not preserved"
                    .to_string(),
                "SDL guard expressions are carried as opaque text".to_string(),
                "concurrent regions are out of subset scope".to_string(),
            ],
        }
    }
}

impl ModelBackend for SdlBackend {
    fn descriptor(&self) -> BackendDescriptor {
        self.descriptor_inner()
    }

    fn check_capabilities(&self, ir: &CanonicalIrPackage) -> CapabilityReport {
        let descriptor = self.descriptor_inner();
        let mut used = FeatureSet::new();
        if !ir.states.is_empty() {
            used.insert("states");
        }
        if !ir.transitions.is_empty() {
            used.insert("transitions");
        }
        if !ir.actions.is_empty() {
            used.insert("actions");
        }
        let missing = descriptor.supported_ir_features.missing_from(&used);
        let mut diagnostics = Vec::new();
        for feature in &missing {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Mapping, 1),
                    format!("SDL backend does not support IR feature `{feature}`"),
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
        let mut lines: Vec<String> = Vec::new();
        lines.push(format!(
            "-- SDL generated by abe-backend-sdl/{}",
            env!("CARGO_PKG_VERSION")
        ));
        lines.push(format!("-- subset {SDL_SUBSET_VERSION}"));
        lines.push(format!("-- source_ir_digest {}", ir.digest()));
        lines.push("STATESPACE".to_string());

        for state in &ir.states {
            lines.push(format!(
                "  state {} {};",
                state.state_id,
                match state.kind {
                    abe_domain::StateKind::Initial => "INITIAL",
                    abe_domain::StateKind::TerminalSuccess => "TERMINAL_SUCCESS",
                    abe_domain::StateKind::TerminalFailure => "TERMINAL_FAILURE",
                    abe_domain::StateKind::TerminalCancelled => "TERMINAL_CANCELLED",
                    abe_domain::StateKind::Waiting => "WAITING",
                    abe_domain::StateKind::Normal => "NORMAL",
                }
            ));
        }

        for transition in &ir.transitions {
            let mut parts: Vec<String> = Vec::new();
            if let Some(guard) = &transition.guard {
                parts.push(format!("guard(\"{}\")", escape_quoted(guard.as_str())));
            }
            for action_ref in &transition.action_refs {
                parts.push(format!("action({})", action_ref.id()));
            }
            let suffix = if parts.is_empty() {
                String::new()
            } else {
                format!(" [{}]", parts.join(", "))
            };
            // The transition identifier enters the generated artifact: without it, `TR-*` cannot be recovered after generate → parse
            // (inference could only rely on source/target pairs, and multiple transitions with the same endpoints would degrade).
            lines.push(format!(
                "  transition {} {} -> {} : {}{};",
                transition.transition_id,
                transition.source_state,
                transition.target_state,
                transition.trigger.name(),
                suffix
            ));
        }

        lines.push("END_STATESPACE;".to_string());
        let content = lines.join("\n");
        let target = options
            .target_name
            .clone()
            .unwrap_or_else(|| format!("{}.sdl", ir.project_id.local_part()));

        let artifact = abe_model::ModelArtifact::new(
            StableId::new(format!("artifact:sdl:{target}")).unwrap(),
            abe_model::ModelArtifactKind::Sdl,
            "sdl",
            env!("CARGO_PKG_VERSION"),
            content,
            ir.digest(),
            "0.1.0",
        );

        Ok(GeneratedArtifact {
            artifact,
            diagnostics: Vec::new(),
        })
    }

    fn parse(
        &self,
        input: &abe_model::ModelArtifact,
        _options: &ParseOptions,
    ) -> Result<ModelDocument, Vec<Diagnostic>> {
        crate::parser::parse_sdl(&input.content)
    }

    fn validate(&self, model: &ModelDocument) -> Result<ValidationReport, Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        for transition in &model.ast.transitions {
            let source_known = model.ast.state(transition.source_state.as_str()).is_some();
            let target_known = model.ast.state(transition.target_state.as_str()).is_some();
            if !source_known || !target_known {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Mapping, 4),
                        format!(
                            "SDL transition `{}` references an unknown state",
                            transition.node.node_id
                        ),
                    )
                    .element_ref(transition.node.node_id.as_str().to_string())
                    .remediation("declare both states in the SDL model")
                    .build(),
                );
            }
        }
        let passed = !diagnostics.iter().any(|d| d.is_blocking());
        Ok(ValidationReport {
            passed,
            diagnostics,
        })
    }
}

/// Escapes quotes and backslashes inside `guard("…")` so that `generate → parse` can restore the original text.
fn escape_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(ch),
        }
    }
    out
}

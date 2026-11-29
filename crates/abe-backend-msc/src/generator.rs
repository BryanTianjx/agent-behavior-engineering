//! MSC subset generator.
//!
//! # Subset language version (`MSC_SUBSET_VERSION = 0.2.0`)
//!
//! The writer **always** produces the 0.2.0 form: every message line carries the IR message identifier
//! (`message <MSG-ID> <sender> => <receiver> : <NAME>`). The identifier token is a mandatory grammar
//! element, so it is **not** read-side interchangeable with the 0.1.0 form (`<sender> => <receiver> : <NAME>`):
//! a 0.1.0 reader treats the keyword `message` as the sender (observed `sender=message`,
//! 0 diagnostics, silently misread). Therefore grammar changes must be reflected as version number changes (QA-R2-003).
//!
//! The reader (`crate::parser`) accepts both the 0.1.0 and 0.2.0 forms: the old form degrades to
//! a `message:<NAME>` identifier. This is **read-side** backward compatibility and does not change the fact that "new output needs a new
//! reader".

use abe_core::{FeatureSet, StableId};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;
use abe_model::{
    BackendCapability, BackendDescriptor, BackendOptions, CapabilityReport, GeneratedArtifact,
    ModelBackend, ModelDocument, ParseOptions, ValidationReport,
};

use crate::parser::parse_msc;

/// The MSC subset version frozen and supported by this backend.
///
/// 0.1.0 → 0.2.0: message lines gain a **mandatory** IR message identifier token
/// (`message <MSG-ID> …`), which a 0.1.0 reader cannot parse correctly.
pub const MSC_SUBSET_VERSION: &str = "0.2.0";

/// MSC Backend.
#[derive(Clone, Debug, Default)]
pub struct MscBackend;

impl MscBackend {
    /// Constructs the backend.
    pub fn new() -> Self {
        Self
    }

    fn descriptor_inner(&self) -> BackendDescriptor {
        BackendDescriptor {
            backend_id: "msc".to_string(),
            backend_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_language_version: MSC_SUBSET_VERSION.to_string(),
            // The MSC subset only carries "who exchanged which messages with whom": participant declarations + message sequences.
            // `states` / `transitions` / `actions` do not enter the generated artifact, so they **must not** be declared
            // as supported features (ABE-CV-02-FU gap 1; declarations must match measured behavior).
            supported_ir_features: FeatureSet::from_iter_str([
                "actors",
                "messages",
                "interactions",
            ]),
            unsupported_features: FeatureSet::from_iter_str([
                "actions",
                "concurrency",
                "htn",
                "states",
                "timing",
                "transitions",
            ]),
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
                "IR states, transitions and actions are not represented in the MSC subset"
                    .to_string(),
                "guards are not represented in the MSC subset".to_string(),
                "timing and concurrency semantics are out of subset scope".to_string(),
            ],
        }
    }
}

impl ModelBackend for MscBackend {
    fn descriptor(&self) -> BackendDescriptor {
        self.descriptor_inner()
    }

    fn check_capabilities(&self, ir: &CanonicalIrPackage) -> CapabilityReport {
        let descriptor = self.descriptor_inner();
        let mut used = FeatureSet::new();
        if !ir.actors.is_empty() {
            used.insert("actors");
        }
        if !ir.states.is_empty() {
            used.insert("states");
        }
        if !ir.transitions.is_empty() {
            used.insert("transitions");
        }
        if !ir.actions.is_empty() {
            used.insert("actions");
        }
        if !ir.messages.is_empty() {
            used.insert("messages");
        }
        if !ir.interactions.is_empty() {
            used.insert("interactions");
        }
        let missing = descriptor.supported_ir_features.missing_from(&used);
        let mut diagnostics = Vec::new();
        for feature in &missing {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Mapping, 1),
                    format!("MSC backend does not support IR feature `{feature}`"),
                )
                .remediation("add the missing model view or lower the behavior profile")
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
            "# MSC generated by abe-backend-msc/{}",
            env!("CARGO_PKG_VERSION")
        ));
        lines.push(format!("# subset {}", MSC_SUBSET_VERSION));
        lines.push(format!("# source_ir_digest {}", ir.digest()));
        lines.push("msc".to_string());
        lines.push(format!("  hscale {}", "auto"));
        lines.push("---".to_string());

        for actor in &ir.actors {
            lines.push(format!("  {} [{}]", actor.actor_id, actor.display_name));
        }
        lines.push("---".to_string());

        // Messages are organized by interaction scenario.
        //
        // Every message line carries the IR message identifier (`message <MSG-ID> <sender> => <receiver> : <NAME>`):
        // a name alone is insufficient to recover the IR (same-named messages are merged, `MSG-*` cannot be recovered),
        // so the identifier must enter the generated artifact (ABE-CV-02-FU gap 2).
        let mut emitted = 0usize;
        for interaction in &ir.interactions {
            lines.push(format!("  // interaction {}", interaction.name));
            for message_ref in &interaction.message_refs {
                if let Some(message) = ir.messages.iter().find(|m| &m.message_id == message_ref) {
                    lines.push(format!(
                        "  message {} {} => {} : {}",
                        message.message_id, message.sender_ref, message.receiver_ref, message.name
                    ));
                    emitted += 1;
                }
            }
        }
        // Messages not referenced by any scenario must also be output, otherwise cross-model checks would miss items
        for message in &ir.messages {
            let referenced = ir
                .interactions
                .iter()
                .any(|i| i.message_refs.contains(&message.message_id));
            if !referenced {
                lines.push(format!(
                    "  message {} {} => {} : {}",
                    message.message_id, message.sender_ref, message.receiver_ref, message.name
                ));
                emitted += 1;
            }
        }

        lines.push("---".to_string());
        let content = lines.join("\n");
        let target = options
            .target_name
            .clone()
            .unwrap_or_else(|| format!("{}.msc", ir.project_id.local_part()));

        let artifact = abe_model::ModelArtifact::new(
            StableId::new(format!("artifact:msc:{}", target)).unwrap(),
            abe_model::ModelArtifactKind::Msc,
            "msc",
            env!("CARGO_PKG_VERSION"),
            content,
            ir.digest(),
            "0.1.0",
        );

        let mut diagnostics = Vec::new();
        if emitted == 0 {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Mapping, 2),
                    "the IR contains no messages: the generated MSC has no interaction".to_string(),
                )
                .remediation("declare messages and interaction scenarios in the IR")
                .build(),
            );
        }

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
        parse_msc(&input.content)
    }

    fn validate(&self, model: &ModelDocument) -> Result<ValidationReport, Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        for message in &model.ast.messages {
            if message.sender == message.receiver {
                diagnostics.push(
                    Diagnostic::warning(
                        DiagnosticCode::new(DiagnosticCategory::Mapping, 3),
                        format!(
                            "message `{}` has the same sender and receiver",
                            message.node.node_id
                        ),
                    )
                    .element_ref(message.node.node_id.as_str().to_string())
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

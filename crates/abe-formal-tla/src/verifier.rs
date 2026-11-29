//! TLA+ Verifier adapter.
//!
//! Reports must carry reproducible evidence: tool version, model input digest, resource configuration, and assumption boundary
//! (ABE-ENG-001 §8.3). When the tool is unavailable, the outcome is fixed to `UNKNOWN`;
//! it **must not** be mapped to a pass.

use std::path::PathBuf;

use abe_core::{Digest, FeatureSet};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;
use abe_model::{
    FormalArtifact, FormalVerifier, Property, VerificationLimits, VerificationOutcome,
    VerificationReport, VerifierDescriptor, UNENCODED_MODEL_DISCLOSURE,
};

use crate::counterexample;
use crate::projector::project_to_tla;
use crate::runner::{TlcOutcome, TlcRunner};

/// Property types supported by this adapter.
pub const TLA_SUPPORTED_PROPERTY_TYPES: &[&str] = &["safety", "liveness", "invariant", "deadlock"];

/// TLA+ Verifier.
#[derive(Clone, Debug, Default)]
pub struct TlaVerifier {
    runner: TlcRunner,
}

impl TlaVerifier {
    /// Construct a Verifier.
    pub fn new(runner: TlcRunner) -> Self {
        Self { runner }
    }

    /// Construct with the default runner.
    pub fn with_default_runner() -> Self {
        Self {
            runner: TlcRunner::default(),
        }
    }

    /// Set the counterexample archive directory; when a counterexample is detected, the trace is written to disk as readable JSON.
    pub fn with_archive_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.runner = self.runner.with_archive_dir(dir);
        self
    }

    /// Set the directory where the module is written.
    pub fn with_workdir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.runner = self.runner.with_workdir(dir);
        self
    }

    /// The resource limits actually in effect for this verification.
    fn effective_limits(&self, limits: &VerificationLimits) -> VerificationLimits {
        VerificationLimits {
            // A caller-supplied timeout takes precedence over the runner default; when 0, fall back to the default.
            timeout_seconds: if limits.timeout_seconds > 0 {
                limits.timeout_seconds
            } else {
                self.runner.timeout_seconds
            },
            memory_limit_mb: limits.memory_limit_mb.or(Some(self.runner.memory_limit_mb)),
            max_states: limits.max_states,
        }
    }
}

/// The model boundary that must be disclosed in the report: dimensions explicitly omitted by the projection, listed one by one.
fn model_boundary(artifact: &FormalArtifact) -> String {
    let mut boundary =
        String::from("guards are projected as opaque expressions and are not evaluated");
    if !artifact.properties_encoded {
        // The semantic-completeness gap must come first: readers should not have to finish the paragraph to discover "not checked".
        boundary = format!("{}; {boundary}", UNENCODED_MODEL_DISCLOSURE);
    }
    if !artifact.omitted_semantics.is_empty() {
        boundary.push_str("; omitted dimensions (not modelled, not claimed): ");
        boundary.push_str(&artifact.omitted_semantics.join("; "));
    }
    boundary
}

/// Assumptions that must be disclosed in the report.
fn assumptions(artifact: &FormalArtifact) -> Vec<String> {
    let mut assumptions = Vec::new();
    if !artifact.properties_encoded {
        assumptions.push(UNENCODED_MODEL_DISCLOSURE.to_string());
    }
    assumptions.push(
        "the model covers only the projected Canonical IR semantics; environment behaviour is not modelled"
            .to_string(),
    );
    assumptions.push(
        "omitted semantic dimensions are not modelled and no conclusion is implied for them"
            .to_string(),
    );
    assumptions.push(
        "the wall-clock timeout is enforced by ABE; the memory bound is recorded as the configured limit and is left to the tool launcher"
            .to_string(),
    );
    assumptions.push(
        "the generated TLC configuration declares `SPECIFICATION Spec` and references only operators the projected module actually defines; property and invariant bodies the projection did not encode as TLA+ predicates are not referenced by the configuration, and a violation the tool reports is attributed to the selected property id"
            .to_string(),
    );
    assumptions
}

impl FormalVerifier for TlaVerifier {
    fn descriptor(&self) -> VerifierDescriptor {
        VerifierDescriptor {
            verifier_id: "tla".to_string(),
            verifier_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_property_types: FeatureSet::from_iter_str(
                TLA_SUPPORTED_PROPERTY_TYPES.iter().copied(),
            ),
            external_tool: Some(self.runner.binary.clone()),
            // The version number comes from `tools/tla/tool.lock.json` (ABE-ENG-001 §4, §11):
            // a missing registration returns None (unknown) and must not fall back to a literal.
            external_tool_version: crate::toolchain::pinned_version().map(str::to_string),
            resource_limits: VerificationLimits {
                timeout_seconds: self.runner.timeout_seconds,
                memory_limit_mb: Some(self.runner.memory_limit_mb),
                max_states: None,
            },
            isolation: "restricted_subprocess".to_string(),
        }
    }

    fn project(
        &self,
        ir: &CanonicalIrPackage,
        properties: &[Property],
    ) -> Result<FormalArtifact, Vec<Diagnostic>> {
        let projection = project_to_tla(ir, properties);
        let mut diagnostics = Vec::new();

        for property in properties {
            if let Some(kind) = &property.property_type {
                if !TLA_SUPPORTED_PROPERTY_TYPES.contains(&kind.as_str()) {
                    diagnostics.push(
                        Diagnostic::warning(
                            DiagnosticCode::new(DiagnosticCategory::Formal, 1),
                            format!(
                                "property type `{kind}` is not in the supported set; it will be reported as UNSUPPORTED"
                            ),
                        )
                        .element_ref(property.property_id.clone())
                        .build(),
                    );
                }
            }
        }

        Ok(FormalArtifact {
            artifact_id: projection.projection_id.clone(),
            verifier_id: "tla".to_string(),
            content: projection.module,
            input_digest: projection.input_digest,
            properties: projection.properties,
            omitted_semantics: projection.omitted_semantics,
            properties_encoded: projection.properties_encoded,
        })
    }

    fn verify(
        &self,
        artifact: &FormalArtifact,
        limits: &VerificationLimits,
    ) -> Result<Vec<VerificationReport>, Vec<Diagnostic>> {
        let mut reports = Vec::new();
        let limits_used = self.effective_limits(limits);
        let boundary = model_boundary(artifact);
        // The "model input digest" is bound to the text actually fed to the tool, not the IR digest:
        // both are recorded, to distinguish "the IR changed" from "the projection changed".
        let input_digest = Digest::of_str(&artifact.content);
        let source_ir_digest = artifact.input_digest.clone();

        if !self.runner.is_available() {
            // The diagnostic must be returned with the report: callers need structured evidence of "why UNKNOWN".
            let unavailable = Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Formal, 2),
                format!(
                    "external verifier `{}` is not available on this machine; verification cannot be claimed",
                    self.runner.binary
                ),
            )
            .remediation("install the pinned tool version or record the property as UNKNOWN")
            .build();
            // The report must still disclose that "the property body was not evaluated", otherwise readers see only "tool missing".
            let mut unavailable_assumptions = assumptions(artifact);
            unavailable_assumptions.push(
                "the external model checker was not available; no conclusion is implied"
                    .to_string(),
            );
            for property in &artifact.properties {
                reports.push(VerificationReport {
                    property_id: property.property_id.clone(),
                    outcome: VerificationOutcome::Unknown,
                    counterexample: None,
                    assumptions: unavailable_assumptions.clone(),
                    model_boundary: Some(boundary.clone()),
                    tool_version: self.runner.tool_version.clone(),
                    input_digest: Some(input_digest.clone()),
                    source_ir_digest: Some(source_ir_digest.clone()),
                    resource_limits: limits_used.clone(),
                    omitted_semantics: artifact.omitted_semantics.clone(),
                    properties_encoded: artifact.properties_encoded,
                    diagnostics: vec![unavailable.clone()],
                });
            }
            return Ok(reports);
        }

        // The projection is in-memory text; TLC can only check files, so write it to disk first (module + its paired `.cfg`).
        // `-config` accepts only a configuration file: the configuration is generated from operators really defined in the module; the property ID serves only as
        // an annotation of "which property was selected this time", **not** a file name (QA-002).
        let materialized = match self.runner.materialize(
            &artifact.artifact_id,
            &artifact.content,
            &artifact.properties,
        ) {
            Ok(materialized) => materialized,
            Err(error) => {
                let diagnostic = Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Formal, 4),
                    format!(
                        "the projected TLA+ module could not be written to disk: {error}; verification cannot be claimed"
                    ),
                )
                .remediation("fix the work directory permissions or record the property as UNKNOWN")
                .build();
                for property in &artifact.properties {
                    reports.push(VerificationReport {
                        property_id: property.property_id.clone(),
                        outcome: VerificationOutcome::Unknown,
                        counterexample: None,
                        assumptions: assumptions(artifact),
                        model_boundary: Some(boundary.clone()),
                        tool_version: self.runner.tool_version.clone(),
                        input_digest: Some(input_digest.clone()),
                        source_ir_digest: Some(source_ir_digest.clone()),
                        resource_limits: limits_used.clone(),
                        omitted_semantics: artifact.omitted_semantics.clone(),
                        properties_encoded: artifact.properties_encoded,
                        diagnostics: vec![diagnostic.clone()],
                    });
                }
                return Ok(reports);
            }
        };

        // ABE-010: make the actually-executed `-Xmx` share its source with memory_limit_mb in the report.
        // Callers may override the default via VerificationLimits; clone the runner with the effective value,
        // to avoid a "report says 1024, actually runs at 2048" lying guarantee.
        let runner = self.runner.clone().with_memory_limit_mb(
            limits_used
                .memory_limit_mb
                .unwrap_or(self.runner.memory_limit_mb),
        );

        for property in &artifact.properties {
            let mut diagnostics = Vec::new();
            let (outcome, runner_output) = match runner.run(
                &materialized.module,
                &materialized.config,
                limits_used.timeout_seconds,
            ) {
                Ok((outcome, output)) => (outcome, output),
                Err(error) => {
                    diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::Formal, 5),
                            format!(
                                "the external model checker could not be executed: {error}; verification cannot be claimed"
                            ),
                        )
                        .element_ref(property.property_id.clone())
                        .build(),
                    );
                    (TlcOutcome::ToolUnavailable, String::new())
                }
            };

            let (mapped, counterexample) = match outcome {
                // "Model generated successfully" is not "model verified": when no property body is
                // encoded, a "no error" report from the tool just says it checked an empty specification.
                TlcOutcome::Verified if !artifact.properties_encoded => {
                    diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::Formal, 7),
                            format!(
                                "the model checker reported no error, but no property or invariant body is encoded in the projection ({UNENCODED_MODEL_DISCLOSURE}); this is NOT a pass"
                            ),
                        )
                        .element_ref(property.property_id.clone())
                        .build(),
                    );
                    (VerificationOutcome::Unknown, None)
                }
                TlcOutcome::Verified => (VerificationOutcome::Verified, None),
                TlcOutcome::CounterexampleFound => {
                    let example = counterexample::parse_output(
                        &property.property_id,
                        &self.runner.tool_version,
                        &runner_output,
                    );
                    if let Some(dir) = &self.runner.archive_dir {
                        if let Err(error) = counterexample::write_archive(&example, dir) {
                            diagnostics.push(
                                Diagnostic::warning(
                                    DiagnosticCode::new(DiagnosticCategory::Formal, 6),
                                    format!(
                                        "the counterexample for `{}` could not be archived to {}: {error}",
                                        property.property_id,
                                        dir.display()
                                    ),
                                )
                                .element_ref(property.property_id.clone())
                                .build(),
                            );
                        }
                    }
                    (
                        VerificationOutcome::CounterexampleFound,
                        Some(example.render()),
                    )
                }
                TlcOutcome::Timeout => (VerificationOutcome::Timeout, None),
                TlcOutcome::Unknown => (VerificationOutcome::Unknown, None),
                TlcOutcome::ToolError => (VerificationOutcome::ToolError, None),
                // An unavailable tool is never a pass.
                TlcOutcome::ToolUnavailable => (VerificationOutcome::Unknown, None),
            };

            reports.push(VerificationReport {
                property_id: property.property_id.clone(),
                outcome: mapped,
                counterexample,
                assumptions: assumptions(artifact),
                model_boundary: Some(boundary.clone()),
                tool_version: self.runner.tool_version.clone(),
                input_digest: Some(input_digest.clone()),
                source_ir_digest: Some(source_ir_digest.clone()),
                resource_limits: limits_used.clone(),
                omitted_semantics: artifact.omitted_semantics.clone(),
                properties_encoded: artifact.properties_encoded,
                diagnostics,
            });
        }

        Ok(reports)
    }
}

/// Compute the projection input digest (for the manifest to record).
pub fn projection_digest(ir: &CanonicalIrPackage) -> Digest {
    ir.digest()
}

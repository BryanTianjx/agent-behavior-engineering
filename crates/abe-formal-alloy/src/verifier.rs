//! Alloy Verifier adapter.
//!
//! Reports must carry reproducible evidence: tool version, model input digest, resource configuration, and assumption boundary
//! (ABE-ENG-001 §8.3). When the Analyzer is unavailable, the outcome is fixed to `UNKNOWN`;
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
use crate::projector::project_to_alloy;
use crate::runner::{AlloyOutcome, AlloyRunner};

/// Property types supported by this adapter.
pub const ALLOY_SUPPORTED_PROPERTY_TYPES: &[&str] = &["structural", "relation", "authorization"];

/// Alloy Verifier.
#[derive(Clone, Debug, Default)]
pub struct AlloyVerifier {
    runner: AlloyRunner,
}

impl AlloyVerifier {
    /// Construct a Verifier.
    pub fn new(runner: AlloyRunner) -> Self {
        Self { runner }
    }

    /// Set the counterexample archive directory; when an instance is detected, the trace is written to disk as readable JSON.
    pub fn with_archive_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.runner = self.runner.with_archive_dir(dir);
        self
    }

    /// Set the directory where the model is written.
    pub fn with_workdir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.runner = self.runner.with_workdir(dir);
        self
    }

    /// The resource limits actually in effect for this verification.
    fn effective_limits(&self, limits: &VerificationLimits) -> VerificationLimits {
        VerificationLimits {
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
    let mut boundary = String::from("the model carries only the projected structural relations");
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
        "the model covers only the projected structural relations of the Canonical IR".to_string(),
    );
    assumptions.push(
        "omitted semantic dimensions are not modelled and no conclusion is implied for them"
            .to_string(),
    );
    assumptions.push(
        "the wall-clock timeout is enforced by ABE; the memory bound is recorded as the configured limit and is left to the tool launcher"
            .to_string(),
    );
    assumptions
}

impl FormalVerifier for AlloyVerifier {
    fn descriptor(&self) -> VerifierDescriptor {
        VerifierDescriptor {
            verifier_id: "alloy".to_string(),
            verifier_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_property_types: FeatureSet::from_iter_str(
                ALLOY_SUPPORTED_PROPERTY_TYPES.iter().copied(),
            ),
            external_tool: Some(self.runner.binary.clone()),
            // The version number comes from `tools/alloy/tool.lock.json` (ABE-ENG-001 §4, §11):
            // a missing registration returns None (unknown) and must not fall back to a literal.
            external_tool_version: crate::toolchain::pinned_version().map(str::to_string),
            resource_limits: VerificationLimits {
                timeout_seconds: self.runner.timeout_seconds,
                memory_limit_mb: Some(2048),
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
        let projection = project_to_alloy(ir, properties);
        Ok(FormalArtifact {
            artifact_id: projection.projection_id.clone(),
            verifier_id: "alloy".to_string(),
            content: projection.model,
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
        let input_digest = Digest::of_str(&artifact.content);
        let source_ir_digest = artifact.input_digest.clone();

        if !self.runner.is_available() {
            // The diagnostic must be returned with the report: callers need structured evidence of "why UNKNOWN".
            let unavailable = Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Formal, 3),
                "the alloy analyzer is not available on this machine; verification cannot be claimed",
            )
            .remediation("install the pinned tool version or record the property as UNKNOWN")
            .build();
            // The report must still disclose that "the property body was not evaluated", otherwise readers see only "tool missing".
            let mut unavailable_assumptions = assumptions(artifact);
            unavailable_assumptions.push(
                "the external analyzer was not available; no conclusion is implied".to_string(),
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

        let model_path = match self
            .runner
            .materialize(&artifact.artifact_id, &artifact.content)
        {
            Ok(path) => path,
            Err(error) => {
                let diagnostic = Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Formal, 14),
                    format!(
                        "the projected Alloy model could not be written to disk: {error}; verification cannot be claimed"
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

        // ABE-010: make the actually-executed `-Xmx` share its source with memory_limit_mb in the report (callers may override the default).
        let runner = self.runner.clone().with_memory_limit_mb(
            limits_used
                .memory_limit_mb
                .unwrap_or(self.runner.memory_limit_mb),
        );

        for property in &artifact.properties {
            let mut diagnostics = Vec::new();
            let (outcome, runner_output) = match runner
                .run(&model_path, limits_used.timeout_seconds)
            {
                Ok((outcome, output)) => (outcome, output),
                Err(error) => {
                    diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::Formal, 15),
                            format!(
                                "the alloy analyzer could not be executed: {error}; verification cannot be claimed"
                            ),
                        )
                        .element_ref(property.property_id.clone())
                        .build(),
                    );
                    (AlloyOutcome::ToolUnavailable, String::new())
                }
            };

            let (mapped, counterexample) = match outcome {
                // "Model generated successfully" is not "model verified": with no `assert`/`check`
                // present, "no counterexample found" only says an empty specification has no counterexample.
                AlloyOutcome::Unsatisfiable if !artifact.properties_encoded => {
                    diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::Formal, 17),
                            format!(
                                "the analyzer reported no counterexample, but no property or invariant body is encoded in the projection ({UNENCODED_MODEL_DISCLOSURE}); this is NOT a pass"
                            ),
                        )
                        .element_ref(property.property_id.clone())
                        .build(),
                    );
                    (VerificationOutcome::Unknown, None)
                }
                AlloyOutcome::Unsatisfiable => (VerificationOutcome::Verified, None),
                AlloyOutcome::Satisfiable => {
                    let example = counterexample::parse_output(
                        &property.property_id,
                        &self.runner.tool_version,
                        &runner_output,
                    );
                    if let Some(dir) = &self.runner.archive_dir {
                        if let Err(error) = counterexample::write_archive(&example, dir) {
                            diagnostics.push(
                                Diagnostic::warning(
                                    DiagnosticCode::new(DiagnosticCategory::Formal, 16),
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
                AlloyOutcome::Timeout => (VerificationOutcome::Timeout, None),
                AlloyOutcome::Unknown => (VerificationOutcome::Unknown, None),
                AlloyOutcome::ToolError => (VerificationOutcome::ToolError, None),
                // An unavailable tool is never a pass.
                AlloyOutcome::ToolUnavailable => (VerificationOutcome::Unknown, None),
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

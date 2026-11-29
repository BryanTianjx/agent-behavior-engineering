//! Petri net verifier adapter (in-process analysis, no external tool).
//!
//! Unlike the TLA+ / Alloy adapters, Petri net analysis runs in-process, so there is **no** external tool
//! version to declare: both `external_tool` and `external_tool_version` are `None`.
//!
//! Verdict semantics (ABE-ENG-001 §8.3):
//! - deadlock marking / unreachable place found ⇒ `COUNTEREXAMPLE_FOUND` (counterexample is reviewable);
//! - exploration truncated ⇒ `UNKNOWN` (**must not** be treated as a pass);
//! - not truncated and no counterexample found ⇒ `VERIFIED`.

use abe_core::{Digest, FeatureSet};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;
use abe_model::{
    FormalArtifact, FormalVerifier, Property, VerificationLimits, VerificationOutcome,
    VerificationReport, VerifierDescriptor,
};

use crate::analysis::PetriAnalyzer;
use crate::net::PetriNet;
use crate::projection::{project_to_petri_net, OMITTED_SEMANTICS};

/// The property types supported by this adapter.
pub const PETRI_SUPPORTED_PROPERTY_TYPES: &[&str] = &["deadlock", "reachability"];

/// The in-process analyzer version (used as `tool_version` in reports, not an external tool version).
fn analyzer_version() -> String {
    format!("abe-analysis-petri@{}", env!("CARGO_PKG_VERSION"))
}

/// Petri net verifier.
#[derive(Clone, Debug, Default)]
pub struct PetriVerifier {
    analyzer: PetriAnalyzer,
}

impl PetriVerifier {
    /// Constructs a verifier.
    pub fn new(analyzer: PetriAnalyzer) -> Self {
        Self { analyzer }
    }

    /// Constructs with the default exploration limit.
    pub fn with_default_analyzer() -> Self {
        Self::default()
    }

    /// The analyzer actually used.
    pub fn analyzer(&self) -> &PetriAnalyzer {
        &self.analyzer
    }

    /// Tightens the exploration limit according to the caller's restriction (the caller can only tighten, not loosen).
    fn effective_analyzer(&self, limits: &VerificationLimits) -> PetriAnalyzer {
        match limits.max_states {
            Some(max_states) if max_states > 0 => {
                PetriAnalyzer::with_limit((max_states as usize).min(self.analyzer.max_markings()))
            }
            _ => self.analyzer.clone(),
        }
    }

    fn assumptions(&self, explored_limit: usize) -> Vec<String> {
        let mut assumptions = vec![format!(
            "the analysis is in-process and bounded to {explored_limit} markings; truncation yields UNKNOWN"
        )];
        assumptions.push(
            "the conclusion covers only the projected IR state machine, not environment behaviour"
                .to_string(),
        );
        assumptions.extend(
            OMITTED_SEMANTICS
                .iter()
                .map(|s| format!("not modelled: {s}")),
        );
        assumptions
    }
}

impl FormalVerifier for PetriVerifier {
    fn descriptor(&self) -> VerifierDescriptor {
        VerifierDescriptor {
            verifier_id: "petri".to_string(),
            verifier_version: env!("CARGO_PKG_VERSION").to_string(),
            supported_property_types: FeatureSet::from_iter_str(
                PETRI_SUPPORTED_PROPERTY_TYPES.iter().copied(),
            ),
            // In-process analysis: no external tool is invoked, so there is no external tool version to declare.
            external_tool: None,
            external_tool_version: None,
            resource_limits: VerificationLimits {
                // In-process analysis has no subprocess timeout; the upper bound is expressed by the marking count limit.
                timeout_seconds: 0,
                memory_limit_mb: None,
                max_states: Some(self.analyzer.max_markings() as u64),
            },
            isolation: "in_process".to_string(),
        }
    }

    fn project(
        &self,
        ir: &CanonicalIrPackage,
        properties: &[Property],
    ) -> Result<FormalArtifact, Vec<Diagnostic>> {
        let net = project_to_petri_net(ir);
        let content = serde_json::to_string_pretty(&net).map_err(|e| {
            vec![Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Formal, 10),
                format!("cannot serialize the projected P/T net: {e}"),
            )
            .build()]
        })?;

        Ok(FormalArtifact {
            artifact_id: format!("petri:{}", ir.package_id.as_str()),
            verifier_id: "petri".to_string(),
            content,
            input_digest: ir.digest(),
            properties: properties.to_vec(),
            omitted_semantics: OMITTED_SEMANTICS.iter().map(|s| (*s).to_string()).collect(),
            // P/T net analysis actually evaluates deadlock / reachability, rather than merely projecting the source text.
            properties_encoded: true,
        })
    }

    fn verify(
        &self,
        artifact: &FormalArtifact,
        limits: &VerificationLimits,
    ) -> Result<Vec<VerificationReport>, Vec<Diagnostic>> {
        let net: PetriNet = serde_json::from_str(&artifact.content).map_err(|e| {
            vec![Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Formal, 11),
                format!("the artifact is not a valid P/T net: {e}"),
            )
            .build()]
        })?;

        let analyzer = self.effective_analyzer(limits);
        let assumptions = self.assumptions(analyzer.max_markings());
        let limits_used = VerificationLimits {
            timeout_seconds: limits.timeout_seconds,
            memory_limit_mb: limits.memory_limit_mb,
            max_states: Some(analyzer.max_markings() as u64),
        };
        let input_digest = Digest::of_str(&artifact.content);
        let source_ir_digest = artifact.input_digest.clone();
        let mut reports = Vec::new();

        for property in &artifact.properties {
            let property_type = property
                .property_type
                .clone()
                .unwrap_or_else(|| property.name.clone());

            let (outcome, counterexample, diagnostics) = match property_type.as_str() {
                "deadlock" => {
                    let report = analyzer.analyze_deadlock(&net);
                    if report.has_deadlock {
                        (
                            VerificationOutcome::CounterexampleFound,
                            Some(format!("deadlock markings: {:?}", report.deadlock_markings)),
                            Vec::new(),
                        )
                    } else if report.truncated {
                        (
                            VerificationOutcome::Unknown,
                            None,
                            vec![truncation_diagnostic(
                                &property.property_id,
                                report.explored_markings,
                            )],
                        )
                    } else {
                        (VerificationOutcome::Verified, None, Vec::new())
                    }
                }
                "reachability" => {
                    let report = analyzer.analyze_reachability(&net);
                    if report.truncated {
                        // When truncated, an "unreachable place" may simply be unexplored and must not be treated as a counterexample.
                        (
                            VerificationOutcome::Unknown,
                            None,
                            vec![truncation_diagnostic(
                                &property.property_id,
                                report.explored_markings,
                            )],
                        )
                    } else if !report.unreachable_places.is_empty() {
                        (
                            VerificationOutcome::CounterexampleFound,
                            Some(format!(
                                "unreachable places: {:?}",
                                report.unreachable_places
                            )),
                            Vec::new(),
                        )
                    } else {
                        (VerificationOutcome::Verified, None, Vec::new())
                    }
                }
                other => (
                    VerificationOutcome::Unsupported,
                    None,
                    vec![Diagnostic::warning(
                        DiagnosticCode::new(DiagnosticCategory::Formal, 12),
                        format!(
                            "property type `{other}` is not supported by the petri analyzer (expected deadlock or reachability)"
                        ),
                    )
                    .element_ref(property.property_id.clone())
                    .build()],
                ),
            };

            reports.push(VerificationReport {
                property_id: property.property_id.clone(),
                outcome,
                counterexample,
                assumptions: assumptions.clone(),
                model_boundary: Some(
                    "the P/T net carries only the state machine skeleton; guards, actions, messages and timing are not modelled"
                        .to_string(),
                ),
                tool_version: analyzer_version(),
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

fn truncation_diagnostic(property_id: &str, explored: usize) -> Diagnostic {
    Diagnostic::warning(
        DiagnosticCode::new(DiagnosticCategory::Formal, 13),
        format!(
            "marking-graph exploration was truncated after {explored} markings; the property could not be decided"
        ),
    )
    .element_ref(property_id.to_string())
    .remediation("raise the marking limit or record the property as UNKNOWN")
    .build()
}

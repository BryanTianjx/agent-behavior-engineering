//! Alloy Verifier 适配。

use abe_core::FeatureSet;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;
use abe_model::{
    FormalArtifact, FormalVerifier, Property, VerificationLimits, VerificationOutcome,
    VerificationReport, VerifierDescriptor,
};

use crate::projector::project_to_alloy;
use crate::runner::{AlloyOutcome, AlloyRunner};

/// 本适配器支持的性质类型。
pub const ALLOY_SUPPORTED_PROPERTY_TYPES: &[&str] = &["structural", "relation", "authorization"];

/// Alloy Verifier。
#[derive(Clone, Debug, Default)]
pub struct AlloyVerifier {
    runner: AlloyRunner,
}

impl AlloyVerifier {
    /// 构造 Verifier。
    pub fn new(runner: AlloyRunner) -> Self {
        Self { runner }
    }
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
            // 版本号来自 `tools/alloy/tool.lock.json`（ABE-ENG-001 §4、§11）：
            // 登记缺失时返回 None（未知），不得回退成字面量。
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
        })
    }

    fn verify(
        &self,
        artifact: &FormalArtifact,
        _limits: &VerificationLimits,
    ) -> Result<Vec<VerificationReport>, Vec<Diagnostic>> {
        let mut reports = Vec::new();

        if !self.runner.is_available() {
            // 诊断必须随报告一起返回：调用方需要「为什么是 UNKNOWN」的结构化证据。
            let unavailable = Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Formal, 3),
                "the alloy analyzer is not available on this machine; verification cannot be claimed",
            )
            .build();
            for property in &artifact.properties {
                reports.push(VerificationReport {
                    property_id: property.property_id.clone(),
                    outcome: VerificationOutcome::Unknown,
                    counterexample: None,
                    assumptions: vec![
                        "the external analyzer was not available; no conclusion is implied"
                            .to_string(),
                    ],
                    model_boundary: None,
                    tool_version: self.runner.tool_version.clone(),
                    diagnostics: vec![unavailable.clone()],
                });
            }
            return Ok(reports);
        }

        for property in &artifact.properties {
            let outcome = self
                .runner
                .run(std::path::Path::new(&artifact.content))
                .map(|(outcome, _)| outcome)
                .unwrap_or(AlloyOutcome::ToolUnavailable);

            let mapped = match outcome {
                AlloyOutcome::Unsatisfiable => VerificationOutcome::Verified,
                AlloyOutcome::Satisfiable => VerificationOutcome::CounterexampleFound,
                AlloyOutcome::Timeout => VerificationOutcome::Timeout,
                AlloyOutcome::Unknown => VerificationOutcome::Unknown,
                AlloyOutcome::ToolError => VerificationOutcome::ToolError,
                AlloyOutcome::ToolUnavailable => VerificationOutcome::Unknown,
            };

            reports.push(VerificationReport {
                property_id: property.property_id.clone(),
                outcome: mapped,
                counterexample: None,
                assumptions: vec![
                    "the model covers only the projected structural relations".to_string()
                ],
                model_boundary: Some(
                    "temporal behaviour and guard semantics are not modelled".to_string(),
                ),
                tool_version: self.runner.tool_version.clone(),
                diagnostics: Vec::new(),
            });
        }

        Ok(reports)
    }
}

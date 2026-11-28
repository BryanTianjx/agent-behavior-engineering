//! TLA+ Verifier 适配。

use abe_core::{Digest, FeatureSet};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_ir::CanonicalIrPackage;
use abe_model::{
    FormalArtifact, FormalVerifier, Property, VerificationLimits, VerificationOutcome,
    VerificationReport, VerifierDescriptor,
};

use crate::projector::project_to_tla;
use crate::runner::{TlcOutcome, TlcRunner};

/// 本适配器支持的性质类型。
pub const TLA_SUPPORTED_PROPERTY_TYPES: &[&str] = &["safety", "liveness", "invariant", "deadlock"];

/// TLA+ Verifier。
#[derive(Clone, Debug, Default)]
pub struct TlaVerifier {
    runner: TlcRunner,
}

impl TlaVerifier {
    /// 构造 Verifier。
    pub fn new(runner: TlcRunner) -> Self {
        Self { runner }
    }

    /// 使用默认运行器构造。
    pub fn with_default_runner() -> Self {
        Self {
            runner: TlcRunner::default(),
        }
    }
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
            // 版本号来自 `tools/tla/tool.lock.json`（ABE-ENG-001 §4、§11）：
            // 登记缺失时返回 None（未知），不得回退成字面量。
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
        })
    }

    fn verify(
        &self,
        artifact: &FormalArtifact,
        limits: &VerificationLimits,
    ) -> Result<Vec<VerificationReport>, Vec<Diagnostic>> {
        let mut reports = Vec::new();
        // 调用方给定的超时优先于 Runner 默认值；为 0 时退回默认值
        let effective_timeout = if limits.timeout_seconds > 0 {
            limits.timeout_seconds
        } else {
            self.runner.timeout_seconds
        };

        if !self.runner.is_available() {
            // 诊断必须随报告一起返回：调用方需要「为什么是 UNKNOWN」的结构化证据。
            let unavailable = Diagnostic::error(
                DiagnosticCode::new(DiagnosticCategory::Formal, 2),
                format!(
                    "external verifier `{}` is not available on this machine; verification cannot be claimed",
                    self.runner.binary
                ),
            )
            .remediation("install the pinned tool version or record the property as UNKNOWN")
            .build();
            for property in &artifact.properties {
                reports.push(VerificationReport {
                    property_id: property.property_id.clone(),
                    outcome: VerificationOutcome::Unknown,
                    counterexample: None,
                    assumptions: vec![
                        "the external model checker was not available; no conclusion is implied"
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
            let (outcome, runner_output) = match self.runner.run(
                std::path::Path::new(&artifact.content),
                &property.property_id,
                effective_timeout,
            ) {
                Ok((outcome, output)) => (outcome, output),
                Err(_) => (TlcOutcome::ToolUnavailable, String::new()),
            };

            let (mapped, counterexample) = match outcome {
                TlcOutcome::Verified => (VerificationOutcome::Verified, None),
                TlcOutcome::CounterexampleFound => (
                    VerificationOutcome::CounterexampleFound,
                    Some(runner_output),
                ),
                TlcOutcome::Timeout => (VerificationOutcome::Timeout, None),
                TlcOutcome::Unknown => (VerificationOutcome::Unknown, None),
                TlcOutcome::ToolError => (VerificationOutcome::ToolError, None),
                TlcOutcome::ToolUnavailable => (VerificationOutcome::Unknown, None),
            };

            reports.push(VerificationReport {
                property_id: property.property_id.clone(),
                outcome: mapped,
                counterexample,
                assumptions: vec![
                    "the model covers only the projected IR semantics; environment behaviour is not modelled"
                        .to_string(),
                ],
                model_boundary: Some(
                    "guards are projected as opaque expressions and are not evaluated".to_string(),
                ),
                tool_version: self.runner.tool_version.clone(),
                diagnostics: Vec::new(),
            });
        }

        Ok(reports)
    }
}

/// 计算投影输入摘要（供 manifest 记录）。
pub fn projection_digest(ir: &CanonicalIrPackage) -> Digest {
    ir.digest()
}

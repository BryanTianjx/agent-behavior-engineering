//! Verifier plugin interface contract (ABE-ENG-001 §8.3).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use abe_core::{Digest, FeatureSet};
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;

/// Counterexample archive format version.
///
/// The archive is **reproducible evidence**: archiving the same input twice must yield the
/// same content and digest (ABE-ENG-001 §8.3, §12.4 POC-013).
pub const COUNTEREXAMPLE_SCHEMA: &str = "abe.counterexample/v1";

/// Projection semantic-completeness disclosure: property and invariant bodies **not
/// checked** must be disclosed with the report.
///
/// The projection hands the Canonical IR state-machine skeleton to the external tool, but in
/// the IR invariants and properties are natural language / controlled text that cannot be
/// mechanically transcribed into decidable predicates. The model is then a
/// **traceability skeleton**, not a checkable specification: a tool report of "no errors"
/// does not constitute evidence that any property holds (ABE-ENG-001 §8.3 "model generation
/// success must not be treated as model verification success").
///
/// This sentence is the single source of truth: the projection artifact, `model_boundary`,
/// `assumptions`, `abe verify` output, and tests all reference it to avoid wording drift.
pub const UNENCODED_MODEL_DISCLOSURE: &str = "property and invariant bodies are not evaluated; the projected model is a traceability skeleton, not a checkable specification";

/// Formal property.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Property {
    /// Property identifier.
    pub property_id: String,
    /// Property name.
    pub name: String,
    /// Property expression (controlled text).
    pub expression: String,
    /// Property category.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub property_type: Option<String>,
}

/// Verification resource limits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationLimits {
    /// Timeout in seconds.
    pub timeout_seconds: u64,
    /// Memory limit (MB).
    pub memory_limit_mb: Option<u64>,
    /// State space limit.
    pub max_states: Option<u64>,
}

impl Default for VerificationLimits {
    fn default() -> Self {
        Self {
            timeout_seconds: 60,
            memory_limit_mb: Some(2048),
            max_states: None,
        }
    }
}

/// Verification outcome.
///
/// `Unknown` / `Timeout` **must not** map to a pass (ABE-ENG-001 §8.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VerificationOutcome {
    /// Proven to pass.
    Verified,
    /// Counterexample found.
    CounterexampleFound,
    /// Outcome unknown.
    Unknown,
    /// Timeout.
    Timeout,
    /// Tool error.
    ToolError,
    /// Unsupported.
    Unsupported,
}

impl VerificationOutcome {
    /// Whether this is a "pass". **Only** `Verified` counts as a pass.
    pub fn is_verified(&self) -> bool {
        matches!(self, VerificationOutcome::Verified)
    }
}

/// Formal artifact (the projected model + tool input digest).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormalArtifact {
    /// Artifact identifier.
    pub artifact_id: String,
    /// Verifier that produced this projection.
    pub verifier_id: String,
    /// Tool input content.
    pub content: String,
    /// Source IR digest of the projection.
    ///
    /// The digest of the "text actually fed to the tool" is recorded in
    /// `VerificationReport.input_digest`: keeping the two apart makes it possible to
    /// distinguish "the IR changed" from "the projection changed" (ABE-ENG-001 §8.3).
    pub input_digest: Digest,
    /// Properties used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    /// Semantic dimensions explicitly declared as omitted by the projection.
    ///
    /// Omitted dimensions **must** be reported with the artifact (ABE-ARCH-001 §8
    /// `Projection`); they must not be implicitly dropped, and the report must not imply
    /// these dimensions were proven.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
    /// Whether property and invariant bodies are really encoded as decidable formulas
    /// (TLA+ predicates / Alloy `assert`).
    ///
    /// `false` means the projection keeps only the traceable original text and the tool
    /// checks no property body: the model is then a traceability skeleton
    /// ([`UNENCODED_MODEL_DISCLOSURE`]), and a tool report of "no errors"
    /// **must not** map to `Verified`.
    ///
    /// When missing it deserializes as `false`: old reports do not claim encoding,
    /// fail-closed.
    #[serde(default)]
    pub properties_encoded: bool,
}

/// A single state in the counterexample trace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterExampleStep {
    /// Step number (starting from 1).
    pub step: usize,
    /// Variable assignments at this step. A `BTreeMap` keeps the serialization order stable.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assignments: BTreeMap<String, String>,
}

/// Normalized counterexample trace.
///
/// A counterexample is **evidence**, not a byproduct of "model generation success": this
/// type is constructed only when the external tool really reported a counterexample
/// (ABE-ENG-001 §8.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterExample {
    /// Archive format version ([`COUNTEREXAMPLE_SCHEMA`]).
    pub schema: String,
    /// Property that was violated.
    pub property_id: String,
    /// Verifier that reported the counterexample.
    pub verifier_id: String,
    /// Tool version that reported the counterexample.
    pub tool_version: String,
    /// One-line summary (the violated invariant / the found instance).
    pub summary: String,
    /// Normalized trace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trace: Vec<CounterExampleStep>,
    /// Supplementary notes that could not be normalized but must be kept (e.g. key points from the tool's raw output).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl CounterExample {
    /// Construct a counterexample archive.
    pub fn new(
        property_id: impl Into<String>,
        verifier_id: impl Into<String>,
        tool_version: impl Into<String>,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            schema: COUNTEREXAMPLE_SCHEMA.to_string(),
            property_id: property_id.into(),
            verifier_id: verifier_id.into(),
            tool_version: tool_version.into(),
            summary: summary.into(),
            trace: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Append one state step.
    pub fn push_step(&mut self, assignments: impl IntoIterator<Item = (String, String)>) {
        let step = self.trace.len() + 1;
        self.trace.push(CounterExampleStep {
            step,
            assignments: assignments.into_iter().collect(),
        });
    }

    /// Canonical JSON (field order and variable order are fixed, so two archives of the
    /// same input are necessarily identical).
    ///
    /// Once the struct is field-serialized, `serde_json`'s field order follows the struct
    /// declaration order; assignments use a `BTreeMap`, so there is no hash-order jitter.
    pub fn canonical_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Counterexample content digest (computed over the canonical JSON).
    pub fn digest(&self) -> Digest {
        Digest::of_str(&self.canonical_json())
    }

    /// Human-readable deterministic text (written to `VerificationReport.counterexample`).
    ///
    /// It consists only of the normalized trace and **does not include** the tool output's
    /// timing / progress lines, so the same input run twice yields the same text and digest.
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "counterexample for `{}` ({} {}, tool {}): {}\n",
            self.property_id, self.verifier_id, self.schema, self.tool_version, self.summary
        ));
        for step in &self.trace {
            out.push_str(&format!("  step {}:", step.step));
            if step.assignments.is_empty() {
                out.push_str(" (no assignments)");
            }
            for (variable, value) in &step.assignments {
                out.push_str(&format!(" {variable} = {value};"));
            }
            out.push('\n');
        }
        for note in &self.notes {
            out.push_str(&format!("  note: {note}\n"));
        }
        out
    }
}

/// Verification report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationReport {
    /// Property identifier.
    pub property_id: String,
    /// Outcome.
    pub outcome: VerificationOutcome,
    /// Counterexample trace (if any).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counterexample: Option<String>,
    /// Assumption declarations: a verification verdict must be bound to its assumptions and model boundary (ABE-ENG-001 §1.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// Model boundary description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_boundary: Option<String>,
    /// Tool version used.
    pub tool_version: String,
    /// Model input digest: the digest of the projection content actually fed to the
    /// external tool.
    ///
    /// "Model generation success" is not "model verification success"; this field only
    /// proves **what input was checked**, it does not carry the verdict (ABE-ENG-001 §8.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_digest: Option<Digest>,
    /// Digest of the Canonical IR that produced this model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ir_digest: Option<Digest>,
    /// Resource limits actually used for this verification (timeout / memory / state space).
    #[serde(default)]
    pub resource_limits: VerificationLimits,
    /// Semantic dimensions explicitly declared as omitted by the projection (disclosed with the report).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
    /// Whether property and invariant bodies were really checked by the tool (see
    /// [`FormalArtifact::properties_encoded`]).
    ///
    /// When `false`, the report self-describes as "traceability skeleton only": `outcome`
    /// can never be `Verified`, because no property body was evaluated
    /// ([`UNENCODED_MODEL_DISCLOSURE`]).
    #[serde(default)]
    pub properties_encoded: bool,
    /// Diagnostics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

impl VerificationReport {
    /// Whether this is judged a pass.
    pub fn is_verified(&self) -> bool {
        self.outcome.is_verified()
    }

    /// Report content digest (used for the reproducibility assertion that "the same input
    /// verified twice gives the same result").
    ///
    /// It covers only the struct fields; `serde_json` outputs structs in declaration order
    /// and sorts `BTreeMap` by key, so the digest is stable.
    pub fn report_digest(&self) -> Digest {
        Digest::of_str(&serde_json::to_string(self).unwrap_or_default())
    }

    /// Whether the report carries complete reproducible evidence (tool version, input
    /// digest, assumptions, model boundary, resource limits).
    ///
    /// Returns `false` when evidence is missing: it must not be judged fully conformant
    /// (ABE-ENG-001 §8.3).
    pub fn has_reproducible_evidence(&self) -> bool {
        !self.tool_version.trim().is_empty()
            && self.input_digest.is_some()
            && !self.assumptions.is_empty()
            && self
                .model_boundary
                .as_deref()
                .is_some_and(|boundary| !boundary.trim().is_empty())
            && self.resource_limits.timeout_seconds > 0
    }
}

/// Verifier descriptor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifierDescriptor {
    /// Verifier identifier.
    pub verifier_id: String,
    /// Verifier version.
    pub verifier_version: String,
    /// Supported property types.
    pub supported_property_types: FeatureSet,
    /// External tool name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool: Option<String>,
    /// External tool version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool_version: Option<String>,
    /// Resource limits.
    pub resource_limits: VerificationLimits,
    /// Isolation mode.
    pub isolation: String,
}

/// Verifier plugin interface.
pub trait FormalVerifier: Send + Sync {
    /// Return the descriptor.
    fn descriptor(&self) -> VerifierDescriptor;

    /// Project the IR and properties into a formal artifact.
    fn project(
        &self,
        ir: &CanonicalIrPackage,
        properties: &[Property],
    ) -> Result<FormalArtifact, Vec<Diagnostic>>;

    /// Run the verification.
    fn verify(
        &self,
        artifact: &FormalArtifact,
        limits: &VerificationLimits,
    ) -> Result<Vec<VerificationReport>, Vec<Diagnostic>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counterexample() -> CounterExample {
        let mut example = CounterExample::new("I2", "tla", "1.7.4", "invariant violated");
        example.push_step([
            ("state".to_string(), "\"CREATED\"".to_string()),
            ("attempt".to_string(), "0".to_string()),
        ]);
        example.push_step([("state".to_string(), "\"READY\"".to_string())]);
        example
    }

    fn report(outcome: VerificationOutcome) -> VerificationReport {
        VerificationReport {
            property_id: "I2".to_string(),
            outcome,
            counterexample: None,
            assumptions: vec!["only projected IR semantics are modelled".to_string()],
            model_boundary: Some("guards are opaque".to_string()),
            tool_version: "1.7.4".to_string(),
            input_digest: Some(Digest::of_str("module")),
            source_ir_digest: Some(Digest::of_str("ir")),
            resource_limits: VerificationLimits::default(),
            omitted_semantics: vec!["message ordering".to_string()],
            properties_encoded: false,
            diagnostics: Vec::new(),
        }
    }

    #[test]
    fn counterexample_render_and_digest_are_deterministic() {
        let first = counterexample();
        let second = counterexample();
        assert_eq!(first.canonical_json(), second.canonical_json());
        assert_eq!(first.digest(), second.digest());
        assert_eq!(first.render(), second.render());

        // variables are sorted by name, independent of insertion order
        assert!(
            first.render().contains("step 2: state = \"READY\";"),
            "render must be readable, got: {}",
            first.render()
        );
        assert_eq!(first.schema, COUNTEREXAMPLE_SCHEMA);
    }

    #[test]
    fn report_digest_is_stable_for_the_same_input() {
        let first = report(VerificationOutcome::Unknown);
        let second = report(VerificationOutcome::Unknown);
        assert_eq!(first.report_digest(), second.report_digest());
        assert_ne!(
            first.report_digest(),
            report(VerificationOutcome::Verified).report_digest(),
            "the outcome must be part of the report digest"
        );
    }

    #[test]
    fn reproducible_evidence_requires_input_digest_assumptions_and_boundary() {
        assert!(report(VerificationOutcome::Unknown).has_reproducible_evidence());

        let mut missing_input = report(VerificationOutcome::Unknown);
        missing_input.input_digest = None;
        assert!(!missing_input.has_reproducible_evidence());

        let mut missing_assumptions = report(VerificationOutcome::Unknown);
        missing_assumptions.assumptions.clear();
        assert!(!missing_assumptions.has_reproducible_evidence());

        let mut blank_boundary = report(VerificationOutcome::Unknown);
        blank_boundary.model_boundary = Some("   ".to_string());
        assert!(!blank_boundary.has_reproducible_evidence());

        let mut no_timeout = report(VerificationOutcome::Unknown);
        no_timeout.resource_limits.timeout_seconds = 0;
        assert!(!no_timeout.has_reproducible_evidence());
    }

    #[test]
    fn only_verified_is_a_pass() {
        for outcome in [
            VerificationOutcome::CounterexampleFound,
            VerificationOutcome::Unknown,
            VerificationOutcome::Timeout,
            VerificationOutcome::ToolError,
            VerificationOutcome::Unsupported,
        ] {
            assert!(
                !report(outcome).is_verified(),
                "{outcome:?} must never be treated as a pass"
            );
        }
        assert!(report(VerificationOutcome::Verified).is_verified());
    }
}

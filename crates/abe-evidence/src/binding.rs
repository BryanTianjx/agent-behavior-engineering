//! Producer binding between evidence requirements and evidence envelopes (ABE-ENG-001 §11, §14).
//!
//! Whether mandatory evidence is complete **cannot** be determined by comparing only `evidence_type` and `trust_level`:
//! although both are `tool_result`, an agent's self-report (`producer_kind = agent`) and a tool artifact
//! (`producer_kind = tool`) carry entirely different trust meanings. When only the first two dimensions are compared,
//! a record produced by another producer / another source can "impersonate" satisfaction of the requirement —
//! especially after the trust level is downgraded by policy (`tool_result` has a policy ceiling of only `self_reported`),
//! the agent's self-report falls exactly at the same level, and the impersonation surface is truly exposed.
//!
//! Therefore an evidence requirement binds four dimensions at once:
//!
//! | Dimension | Criterion |
//! | --- | --- |
//! | `evidence_type` | equal |
//! | `producer_kind` | equal (**must be bound**; missing means unsatisfiable) |
//! | `source` | equal, or the envelope's `source_ref` is prefixed by `source` (**must be bound**; missing means unsatisfiable) |
//! | `trust_level` | consumer-verified effective level >= required level (producer self-report is ignored unless `consumer_verified`) |
//!
//! "Treat a missing binding as unsatisfiable" is a fail-closed choice: a requirement that does not declare the expected producer
//! cannot determine whether any record comes from the expected producer, so it must not be satisfied by any record.

use crate::envelope::{EvidenceEnvelope, EvidenceType, ProducerKind};
use crate::trust::TrustLevel;

/// The binding of an evidence requirement to an evidence envelope.
///
/// Constructed by the caller from the contract / IR evidence-requirement fields (all fields are machine-readable names);
/// the decision logic is centralized here to avoid writing the rules twice in conformance checking and IR validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvidenceRequirementBinding<'a> {
    /// The required evidence type (machine-readable name, e.g. `tool_result`).
    pub evidence_type: &'a str,
    /// The minimum required trust level (machine-readable name, e.g. `self_reported`).
    pub trust_level: &'a str,
    /// The required producer kind (machine-readable name, e.g. `tool`).
    ///
    /// `None` / an empty string means **unbound** — the requirement cannot be satisfied by any envelope.
    pub producer_kind: Option<&'a str>,
    /// The required evidence source (e.g. `read-only-tool`).
    ///
    /// An empty string means **unbound** — the requirement cannot be satisfied by any envelope.
    pub source: &'a str,
}

/// The specific dimension by which an envelope fails the binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingGap {
    /// The requirement does not declare `producer_kind`: the producer cannot be determined, treated as unsatisfiable.
    UnboundProducerKind,
    /// The declared `producer_kind` is not a known producer kind: the producer cannot be determined, treated as unsatisfiable.
    UnknownProducerKind,
    /// The requirement does not declare `source`: the source cannot be determined, treated as unsatisfiable.
    UnboundSource,
    /// Evidence type mismatch.
    EvidenceType,
    /// Producer kind mismatch (the "another producer" impersonation surface).
    ProducerKind,
    /// Source mismatch (the "another source" impersonation surface).
    Source,
    /// Trust level is below the requirement.
    TrustLevel,
    /// The envelope was not independently consumer-verified, or has no effective
    /// trust level; it cannot satisfy any trust requirement (fail-closed).
    UnverifiedEvidence,
}

impl BindingGap {
    /// Dimension name (for diagnostic messages).
    pub fn dimension(&self) -> &'static str {
        match self {
            BindingGap::UnboundProducerKind
            | BindingGap::UnknownProducerKind
            | BindingGap::ProducerKind => "producer_kind",
            BindingGap::UnboundSource | BindingGap::Source => "source",
            BindingGap::EvidenceType => "evidence_type",
            BindingGap::TrustLevel => "trust_level",
            BindingGap::UnverifiedEvidence => "verification",
        }
    }

    /// Whether "the requirement itself has no usable binding" — no envelope can satisfy it.
    pub fn is_unbound(&self) -> bool {
        matches!(
            self,
            BindingGap::UnboundProducerKind
                | BindingGap::UnknownProducerKind
                | BindingGap::UnboundSource
        )
    }
}

impl<'a> EvidenceRequirementBinding<'a> {
    /// Determines whether an envelope satisfies the binding, using the
    /// **consumer-derived** effective trust level; returns `None` when satisfied.
    ///
    /// `effective_level` is the level the consumer established for this
    /// evidence (from a consumer receipt). `None` means "the consumer
    /// established nothing", which is treated as unsatisfiable (fail-closed):
    /// the producer's own `consumer_verified` / `effective_trust_level`
    /// markers are never read here.
    ///
    /// Decision order: binding completeness of the requirement → `evidence_type` → `producer_kind` →
    /// `source` → `trust_level`. Identity (who produced it, where it came from) is judged before level,
    /// so the diagnostic points to "impersonation" rather than "insufficient level".
    pub fn gap_with_level(
        &self,
        envelope: &EvidenceEnvelope,
        effective_level: Option<TrustLevel>,
    ) -> Option<BindingGap> {
        // 1. The requirement itself must be decidable: unbound / unknown producer kind / unbound source → unsatisfiable
        if let Some(gap) = self.requirement_gap() {
            return Some(gap);
        }
        let required_kind = self
            .known_producer_kind()
            .expect("requirement_gap() ensures the producer kind is known");
        let required_source = self.source.trim();

        // 2. Evidence type
        if !self.evidence_type_matches(envelope) {
            return Some(BindingGap::EvidenceType);
        }

        // 3. Producer kind (who produced it)
        if envelope.producer_kind != required_kind {
            return Some(BindingGap::ProducerKind);
        }

        // 4. Source (where it came from)
        if !source_matches(required_source, envelope) {
            return Some(BindingGap::Source);
        }

        // 5. Trust level: the consumer-verified effective level, never the producer's self-report.
        let effective = match effective_level {
            Some(level) => level,
            None => return Some(BindingGap::UnverifiedEvidence),
        };
        match TrustLevel::parse(self.trust_level) {
            Some(required) => {
                if effective < required {
                    return Some(BindingGap::TrustLevel);
                }
            }
            // Unknown level name is not orderable; fail closed instead of falling back to
            // lexicographic string comparison (REV-017).
            None => return Some(BindingGap::TrustLevel),
        }

        None
    }

    /// Checks only whether the **requirement itself** is decidable; `Some(gap)` means no envelope can satisfy it.
    ///
    /// Exposed separately so that when "no evidence was provided" we can still state that "what is missing is the requirement-side binding",
    /// rather than generically saying "no evidence".
    pub fn requirement_gap(&self) -> Option<BindingGap> {
        match self.producer_kind.map(str::trim) {
            Some(raw) if !raw.is_empty() => {
                if ProducerKind::parse(raw).is_none() {
                    return Some(BindingGap::UnknownProducerKind);
                }
            }
            _ => return Some(BindingGap::UnboundProducerKind),
        }
        if self.source.trim().is_empty() {
            return Some(BindingGap::UnboundSource);
        }
        None
    }

    /// Whether the envelope's evidence type matches the requirement.
    pub fn evidence_type_matches(&self, envelope: &EvidenceEnvelope) -> bool {
        match EvidenceType::parse(self.evidence_type) {
            Some(required) => envelope.evidence_type == required,
            None => envelope.evidence_type.as_str() == self.evidence_type,
        }
    }

    /// The producer kind declared by the requirement (already validated as parseable).
    fn known_producer_kind(&self) -> Option<ProducerKind> {
        self.producer_kind
            .map(str::trim)
            .filter(|raw| !raw.is_empty())
            .and_then(ProducerKind::parse)
    }

    /// Whether the envelope satisfies the binding, using the
    /// **consumer-derived** effective trust level.
    pub fn is_satisfied_by_with_level(
        &self,
        envelope: &EvidenceEnvelope,
        effective_level: Option<TrustLevel>,
    ) -> bool {
        self.gap_with_level(envelope, effective_level).is_none()
    }

    /// Whether the envelope satisfies the binding, reading the producer's own
    /// `consumer_verified` / `effective_trust_level` markers.
    ///
    /// **Compatibility only.** Those markers are producer-writable, so this
    /// method must not be used to decide trust: a consumer decides with
    /// [`EvidenceRequirementBinding::is_satisfied_by_with_level`], using the
    /// level established by its own verifier.
    pub fn is_satisfied_by(&self, envelope: &EvidenceEnvelope) -> bool {
        self.gap(envelope).is_none()
    }

    /// Whether the envelope satisfies the binding, reading the producer's own
    /// `consumer_verified` / `effective_trust_level` markers.
    ///
    /// **Compatibility only** — see
    /// [`EvidenceRequirementBinding::is_satisfied_by`].
    pub fn gap(&self, envelope: &EvidenceEnvelope) -> Option<BindingGap> {
        let producer_asserted = if envelope.consumer_verified {
            envelope.effective_trust_level
        } else {
            None
        };
        self.gap_with_level(envelope, producer_asserted)
    }
}

/// Whether the source matches.
///
/// Two equivalent spellings are accepted:
/// - the producer's self-reported name equals the required source (`producer = "read-only-tool"`);
/// - the evidence's `source_ref` has the required source as a **whole-segment prefix**
///   (requiring `runtime://exec-1` binds `runtime://exec-1/capability`).
///
/// Prefix matching requires a separator or end-of-string after the prefix, to avoid
/// `tool://read-only` incorrectly binding `tool://read-only-tool`.
fn source_matches(required_source: &str, envelope: &EvidenceEnvelope) -> bool {
    if envelope.producer == required_source {
        return true;
    }
    match envelope.source_ref.strip_prefix(required_source) {
        Some(rest) => {
            rest.is_empty()
                || rest.starts_with('/')
                || rest.starts_with(':')
                || rest.starts_with('#')
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use abe_core::{Digest, StableId};

    /// Constructs an envelope; `producer_kind` and `trust_level` are specified by the caller.
    /// The helper models a consumer-verified envelope: `consumer_verified` is true and the
    /// effective trust level equals the declared level. Producer-only samples are built in the
    /// dedicated negative test by clearing those fields.
    fn envelope(
        evidence_type: EvidenceType,
        producer: &str,
        producer_kind: ProducerKind,
        source_ref: &str,
        trust_level: TrustLevel,
    ) -> EvidenceEnvelope {
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev-binding").expect("valid id"),
            evidence_type,
            producer,
            producer_kind,
            StableId::new("exec-1").expect("valid id"),
            "2026-11-28T10:00:00Z",
            "tc-1",
            source_ref,
            Digest::of_str("payload"),
        );
        envelope.trust_level = trust_level;
        envelope.consumer_verified = true;
        envelope.effective_trust_level = Some(trust_level);
        envelope
    }

    fn tool_result_requirement() -> EvidenceRequirementBinding<'static> {
        EvidenceRequirementBinding {
            evidence_type: "tool_result",
            trust_level: "self_reported",
            producer_kind: Some("tool"),
            source: "read-only-tool",
        }
    }

    /// Constructs a producer-only envelope: no consumer verification and no effective
    /// trust level. Use this for negative cases; the positive helper models verifier output.
    fn producer_envelope(
        evidence_type: EvidenceType,
        producer: &str,
        producer_kind: ProducerKind,
        source_ref: &str,
        trust_level: TrustLevel,
    ) -> EvidenceEnvelope {
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev-binding").expect("valid id"),
            evidence_type,
            producer,
            producer_kind,
            StableId::new("exec-1").expect("valid id"),
            "2026-11-28T10:00:00Z",
            "tc-1",
            source_ref,
            Digest::of_str("payload"),
        );
        envelope.trust_level = trust_level;
        envelope
    }

    fn human_authorized_requirement() -> EvidenceRequirementBinding<'static> {
        EvidenceRequirementBinding {
            evidence_type: "tool_result",
            trust_level: "human_authorized",
            producer_kind: Some("tool"),
            source: "read-only-tool",
        }
    }

    /// AC1 comparison table: requirement × envelope → satisfied / unsatisfied (and which dimension is missing).
    ///
    /// Each row explicitly names "which requirement", so the same table can hold both "requirement fully bound"
    /// impersonation samples and "requirement itself unbound" fail-closed samples.
    #[test]
    fn requirement_binding_table() {
        let requirement = tool_result_requirement();
        let unbound_kind = EvidenceRequirementBinding {
            producer_kind: None,
            ..requirement
        };
        let cases: Vec<(
            &str,
            EvidenceRequirementBinding<'_>,
            EvidenceEnvelope,
            Option<BindingGap>,
        )> = vec![
            (
                "tool + tool_result + self_reported + same-name source",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::SelfReported,
                ),
                None,
            ),
            (
                "tool + tool_result + self_reported (different source_ref but same self-reported name)",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://tc-1",
                    TrustLevel::SelfReported,
                ),
                None,
            ),
            (
                "tool + tool_result + runtime_observed (above the lower bound also satisfies)",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::RuntimeObserved,
                ),
                None,
            ),
            (
                "agent + tool_result + self_reported (agent impersonating a tool artifact)",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "compromised-agent",
                    ProducerKind::Agent,
                    "agent://self-report",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::ProducerKind),
            ),
            (
                "runtime + tool_result + runtime_observed (runtime impersonating a tool artifact)",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "reference-runtime",
                    ProducerKind::Runtime,
                    "runtime://exec-1",
                    TrustLevel::RuntimeObserved,
                ),
                Some(BindingGap::ProducerKind),
            ),
            (
                "tool + tool_result + another source",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "other-tool",
                    ProducerKind::Tool,
                    "tool://other/result",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::Source),
            ),
            (
                "tool + tool_result + prefix overreach (tool://read-only-tool must not bind read-only-tool)",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "",
                    ProducerKind::Tool,
                    "tool://read-only-tool/result",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::Source),
            ),
            (
                "tool + runtime_observation (type mismatch)",
                requirement,
                envelope(
                    EvidenceType::RuntimeObservation,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::EvidenceType),
            ),
            (
                "tool + tool_result + unverified (below the lower bound)",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::Unverified,
                ),
                Some(BindingGap::TrustLevel),
            ),
            (
                "requirement unbound producer_kind → no envelope satisfies it",
                unbound_kind,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::UnboundProducerKind),
            ),
        ];

        for (name, binding, envelope, expected) in cases {
            let satisfied = binding.is_satisfied_by(&envelope);
            if let Some(expected) = expected {
                assert!(
                    !satisfied,
                    "{name}: should not be satisfied, but was judged satisfied"
                );
                assert_eq!(
                    binding.gap(&envelope),
                    Some(expected),
                    "{name}: missing dimension should be {expected:?}"
                );
            } else {
                assert!(
                    satisfied,
                    "{name}: should be satisfied, but missing {:?}",
                    binding.gap(&envelope)
                );
            }
        }
    }

    /// When a requirement has unbound `producer_kind` / `source`, treat it as unsatisfiable (fail-closed).
    #[test]
    fn unbound_requirements_cannot_be_satisfied() {
        let envelope = envelope(
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            "tool://read-only/result",
            TrustLevel::ExternallyConfirmed,
        );

        let no_kind = EvidenceRequirementBinding {
            producer_kind: None,
            ..tool_result_requirement()
        };
        assert_eq!(
            no_kind.gap(&envelope),
            Some(BindingGap::UnboundProducerKind)
        );
        assert!(no_kind.gap(&envelope).expect("gap").is_unbound());

        let blank_kind = EvidenceRequirementBinding {
            producer_kind: Some("   "),
            ..tool_result_requirement()
        };
        assert_eq!(
            blank_kind.gap(&envelope),
            Some(BindingGap::UnboundProducerKind)
        );

        let unknown_kind = EvidenceRequirementBinding {
            producer_kind: Some("tool-v2"),
            ..tool_result_requirement()
        };
        assert_eq!(
            unknown_kind.gap(&envelope),
            Some(BindingGap::UnknownProducerKind)
        );

        let no_source = EvidenceRequirementBinding {
            source: "",
            ..tool_result_requirement()
        };
        assert_eq!(no_source.gap(&envelope), Some(BindingGap::UnboundSource));
    }

    /// When the source is written as a URI prefix, a **whole-segment prefix** of `source_ref` counts as bound;
    /// another execution (`runtime://exec-2/...`) must not impersonate it.
    #[test]
    fn uri_style_sources_bind_by_source_ref_prefix() {
        let requirement = EvidenceRequirementBinding {
            evidence_type: "runtime_observation",
            trust_level: "runtime_observed",
            producer_kind: Some("runtime"),
            source: "runtime://exec-1",
        };
        let same_execution = envelope(
            EvidenceType::RuntimeObservation,
            "reference-runtime",
            ProducerKind::Runtime,
            "runtime://exec-1/capability",
            TrustLevel::RuntimeObserved,
        );
        assert_eq!(requirement.gap(&same_execution), None);

        let other_execution = envelope(
            EvidenceType::RuntimeObservation,
            "reference-runtime",
            ProducerKind::Runtime,
            "runtime://exec-2/capability",
            TrustLevel::RuntimeObserved,
        );
        assert_eq!(
            requirement.gap(&other_execution),
            Some(BindingGap::Source),
            "observations produced by another execution must not bind this execution's requirement"
        );
    }

    /// Diagnostic dimension names and the semantics of `is_unbound` must be stable (diagnostic messages depend on them).
    #[test]
    fn gap_dimensions_are_stable() {
        assert_eq!(BindingGap::ProducerKind.dimension(), "producer_kind");
        assert_eq!(BindingGap::UnboundProducerKind.dimension(), "producer_kind");
        assert_eq!(BindingGap::UnknownProducerKind.dimension(), "producer_kind");
        assert_eq!(BindingGap::Source.dimension(), "source");
        assert_eq!(BindingGap::UnboundSource.dimension(), "source");
        assert_eq!(BindingGap::EvidenceType.dimension(), "evidence_type");
        assert_eq!(BindingGap::TrustLevel.dimension(), "trust_level");
        assert_eq!(BindingGap::UnverifiedEvidence.dimension(), "verification");
        assert!(BindingGap::UnboundSource.is_unbound());
        assert!(!BindingGap::Source.is_unbound());
        assert!(!BindingGap::TrustLevel.is_unbound());
        assert!(!BindingGap::UnverifiedEvidence.is_unbound());
    }

    /// The binding must not accept producer self-asserted trust: unverified envelopes and
    /// producer-forged effective levels must fail closed, and the effective level must be used.
    #[test]
    fn consumer_verified_effective_trust_is_required() {
        let requirement = human_authorized_requirement();

        // Producer claims human_authorized, but the consumer did not verify it and no effective level exists.
        let unverified = producer_envelope(
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            "tool://read-only/result",
            TrustLevel::HumanAuthorized,
        );
        assert_eq!(
            requirement.gap(&unverified),
            Some(BindingGap::UnverifiedEvidence),
            "producer self-asserted trust must not satisfy a high-trust requirement"
        );

        // Consumer-verified, but the effective level is capped at self_reported (identity/signature not verified).
        let capped = envelope(
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            "tool://read-only/result",
            TrustLevel::SelfReported,
        );
        assert_eq!(requirement.gap(&capped), Some(BindingGap::TrustLevel));

        // Producer-forged effective level while consumer_verified=false is still rejected.
        let mut forged_effective = producer_envelope(
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            "tool://read-only/result",
            TrustLevel::HumanAuthorized,
        );
        forged_effective.effective_trust_level = Some(TrustLevel::HumanAuthorized);
        assert_eq!(
            requirement.gap(&forged_effective),
            Some(BindingGap::UnverifiedEvidence),
            "consumer_verified=false must dominate any producer-supplied effective level"
        );

        // Genuinely consumer-verified with effective human_authorized satisfies.
        let verified = envelope(
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            "tool://read-only/result",
            TrustLevel::HumanAuthorized,
        );
        assert_eq!(requirement.gap(&verified), None);
    }

    /// REV-017: an unparseable required level must fail closed, never fall back to
    /// lexicographic string comparison (e.g. "aaa" vs "runtime_observed").
    #[test]
    fn unknown_required_trust_level_fails_closed() {
        let requirement = EvidenceRequirementBinding {
            evidence_type: "tool_result",
            trust_level: "aaa_not_a_level",
            producer_kind: Some("tool"),
            source: "tool://read-only/result",
        };
        let verified = envelope(
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            "tool://read-only/result",
            TrustLevel::RuntimeObserved,
        );
        assert_eq!(
            requirement.gap(&verified),
            Some(BindingGap::TrustLevel),
            "an unknown required level must not be ordered against the effective level"
        );
    }
}

//! Evidence trust levels and trust policy.

use serde::{Deserialize, Serialize};

use crate::envelope::{EvidenceEnvelope, EvidenceType, ProducerKind, VerificationStatus};

/// Trust level.
///
/// The level is determined by the **verification policy**; an agent must not declare its own elevation (ABE-ENG-001 §11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustLevel {
    /// Untrusted.
    Unverified,
    /// Self-reported level: represents only the agent's or tool's own claim.
    SelfReported,
    /// Runtime-observed level: an observation from a trusted runtime.
    RuntimeObserved,
    /// Externally-confirmed level: an independent confirmation from an external system.
    ExternallyConfirmed,
    /// Human-authorized level: from human approval.
    HumanAuthorized,
}

impl TrustLevel {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            TrustLevel::Unverified => "unverified",
            TrustLevel::SelfReported => "self_reported",
            TrustLevel::RuntimeObserved => "runtime_observed",
            TrustLevel::ExternallyConfirmed => "externally_confirmed",
            TrustLevel::HumanAuthorized => "human_authorized",
        }
    }
}

impl TrustLevel {
    /// Parses a machine-readable name.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "unverified" => Some(TrustLevel::Unverified),
            "self_reported" => Some(TrustLevel::SelfReported),
            "runtime_observed" => Some(TrustLevel::RuntimeObserved),
            "externally_confirmed" => Some(TrustLevel::ExternallyConfirmed),
            "human_authorized" => Some(TrustLevel::HumanAuthorized),
            _ => None,
        }
    }
}

/// Trust policy: determines the trust level from producer, evidence type, and verification status.
///
/// Key rule: **an agent self-report is never higher than `SelfReported`**, even when its `verification_status`
/// is `Verified` (a self-report can only be elevated by confirmation from an external source).
#[derive(Clone, Copy, Debug, Default)]
pub struct TrustPolicy;

impl TrustPolicy {
    /// Computes the trust level.
    pub fn evaluate(
        producer_kind: ProducerKind,
        evidence_type: EvidenceType,
        verification_status: VerificationStatus,
    ) -> TrustLevel {
        if verification_status == VerificationStatus::Failed {
            return TrustLevel::Unverified;
        }
        match producer_kind {
            ProducerKind::Agent => TrustLevel::SelfReported,
            ProducerKind::Runtime => TrustLevel::RuntimeObserved,
            ProducerKind::Tool => match evidence_type {
                EvidenceType::ExternalConfirmation => TrustLevel::ExternallyConfirmed,
                _ => TrustLevel::SelfReported,
            },
            ProducerKind::ExternalSystem => TrustLevel::ExternallyConfirmed,
            ProducerKind::Human => TrustLevel::HumanAuthorized,
            ProducerKind::TestHarness => TrustLevel::ExternallyConfirmed,
        }
    }

    /// The trust level that a piece of evidence can **declare at most**.
    ///
    /// The declareable ceiling **is** the policy value [`TrustPolicy::evaluate`]: the trust level is determined only by the verification policy
    /// (ABE-ENG-001 §11: "evidence trustworthiness must not be elevated by the agent's own declaration; the trust level is determined by
    /// the verification policy"). Therefore there is no "extra allowance inherent to a producer kind" — `evaluate`
    /// is both the effective level and the declareable ceiling; declaring a higher level is over-leveling (forgery).
    ///
    /// There is only one conditional relaxation, carried by the **evidence type**, not by the producer kind:
    /// `Tool` may be elevated only when the evidence type is [`EvidenceType::ExternalConfirmation`]
    /// (the tool merely **proxies** an external system's confirmation receipt), in which case `ExternallyConfirmed` applies; the same `Tool`
    /// kind with a `tool_result` is just the tool's own claim, with a ceiling of `SelfReported`. This neither falsely reports
    /// a legitimate "tool relaying external confirmation", nor lets a tool elevate itself two levels using its own artifact.
    pub fn max_assertable(
        producer_kind: ProducerKind,
        evidence_type: EvidenceType,
        verification_status: VerificationStatus,
    ) -> TrustLevel {
        Self::evaluate(producer_kind, evidence_type, verification_status)
    }

    /// Whether the declared `trust_level` exceeds this evidence's policy ceiling.
    pub fn is_trust_escalation(envelope: &EvidenceEnvelope) -> bool {
        envelope.trust_level
            > Self::max_assertable(
                envelope.producer_kind,
                envelope.evidence_type,
                envelope.verification_status,
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_self_report_is_capped_at_self_reported() {
        let level = TrustPolicy::evaluate(
            ProducerKind::Agent,
            EvidenceType::AgentSelfReport,
            VerificationStatus::Verified,
        );
        assert_eq!(level, TrustLevel::SelfReported);
    }

    #[test]
    fn failed_verification_is_unverified() {
        let level = TrustPolicy::evaluate(
            ProducerKind::Runtime,
            EvidenceType::RuntimeObservation,
            VerificationStatus::Failed,
        );
        assert_eq!(level, TrustLevel::Unverified);
    }

    #[test]
    fn human_approval_is_highest() {
        let level = TrustPolicy::evaluate(
            ProducerKind::Human,
            EvidenceType::HumanApproval,
            VerificationStatus::Verified,
        );
        assert_eq!(level, TrustLevel::HumanAuthorized);
    }

    fn envelope(
        producer_kind: ProducerKind,
        evidence_type: EvidenceType,
        trust_level: TrustLevel,
        verification_status: VerificationStatus,
    ) -> EvidenceEnvelope {
        let mut envelope = EvidenceEnvelope::new(
            abe_core::StableId::new("ev-forgery").expect("valid id"),
            evidence_type,
            "test-producer",
            producer_kind,
            abe_core::StableId::new("exec-forgery").expect("valid id"),
            "2026-11-28T10:00:00Z",
            "exec-forgery",
            "test://forgery",
            abe_core::Digest::of_str("payload"),
        );
        envelope.trust_level = trust_level;
        envelope.verification_status = verification_status;
        envelope
    }

    #[test]
    fn agent_cannot_assert_more_than_self_reported() {
        // Over-leveling declaration: an agent self-report claiming "human authorized", even with verification_status of Verified
        let forged = envelope(
            ProducerKind::Agent,
            EvidenceType::AgentSelfReport,
            TrustLevel::HumanAuthorized,
            VerificationStatus::Verified,
        );
        assert!(TrustPolicy::is_trust_escalation(&forged));
        assert_eq!(
            TrustPolicy::max_assertable(
                ProducerKind::Agent,
                EvidenceType::AgentSelfReport,
                VerificationStatus::Verified
            ),
            TrustLevel::SelfReported
        );
    }

    #[test]
    fn agent_self_report_at_its_ceiling_is_not_an_escalation() {
        let honest = envelope(
            ProducerKind::Agent,
            EvidenceType::AgentSelfReport,
            TrustLevel::SelfReported,
            VerificationStatus::Verified,
        );
        assert!(!TrustPolicy::is_trust_escalation(&honest));
    }

    #[test]
    fn runtime_cannot_assert_external_confirmation() {
        let forged = envelope(
            ProducerKind::Runtime,
            EvidenceType::RuntimeObservation,
            TrustLevel::ExternallyConfirmed,
            VerificationStatus::Verified,
        );
        assert!(TrustPolicy::is_trust_escalation(&forged));
    }

    /// AC1 comparison table: the policy value is what the reference implementation should produce (`evaluate` == `max_assertable`).
    #[test]
    fn policy_value_is_the_assertable_ceiling_for_every_producer_and_type() {
        let table = [
            (
                ProducerKind::Agent,
                EvidenceType::AgentSelfReport,
                TrustLevel::SelfReported,
            ),
            (
                ProducerKind::Runtime,
                EvidenceType::RuntimeObservation,
                TrustLevel::RuntimeObserved,
            ),
            (
                ProducerKind::Runtime,
                EvidenceType::ToolResult,
                TrustLevel::RuntimeObserved,
            ),
            (
                ProducerKind::Tool,
                EvidenceType::ToolResult,
                TrustLevel::SelfReported,
            ),
            (
                ProducerKind::Tool,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
            ),
            (
                ProducerKind::ExternalSystem,
                EvidenceType::ToolResult,
                TrustLevel::ExternallyConfirmed,
            ),
            (
                ProducerKind::Human,
                EvidenceType::HumanApproval,
                TrustLevel::HumanAuthorized,
            ),
            (
                ProducerKind::TestHarness,
                EvidenceType::TestResult,
                TrustLevel::ExternallyConfirmed,
            ),
        ];
        for (producer_kind, evidence_type, expected) in table {
            assert_eq!(
                TrustPolicy::evaluate(producer_kind, evidence_type, VerificationStatus::Verified),
                expected,
                "evaluate({producer_kind:?}, {evidence_type:?}) is inconsistent with the policy table"
            );
            assert_eq!(
                TrustPolicy::max_assertable(
                    producer_kind,
                    evidence_type,
                    VerificationStatus::Verified
                ),
                expected,
                "the declareable ceiling must equal the policy value ({producer_kind:?}, {evidence_type:?})"
            );
        }
    }

    #[test]
    fn tool_result_at_its_ceiling_is_not_an_escalation() {
        // Honest output: a tool result can only be self-reported per policy (SelfReported), exactly at the ceiling
        let honest = envelope(
            ProducerKind::Tool,
            EvidenceType::ToolResult,
            TrustLevel::SelfReported,
            VerificationStatus::Verified,
        );
        assert!(!TrustPolicy::is_trust_escalation(&honest));
    }

    #[test]
    fn tool_result_cannot_claim_external_confirmation() {
        // Regression: the reference runtime once wrote tool_result directly as externally_confirmed,
        // two levels above the policy value — such a declaration must now be recognized as over-leveling (ABE-CONF-017).
        let forged = envelope(
            ProducerKind::Tool,
            EvidenceType::ToolResult,
            TrustLevel::ExternallyConfirmed,
            VerificationStatus::Verified,
        );
        assert!(TrustPolicy::is_trust_escalation(&forged));
        assert_eq!(
            TrustPolicy::max_assertable(
                ProducerKind::Tool,
                EvidenceType::ToolResult,
                VerificationStatus::Verified
            ),
            TrustLevel::SelfReported
        );
    }

    #[test]
    fn tool_relayed_external_confirmation_is_not_an_escalation() {
        // Conditional relaxation: a tool **proxying** external confirmation (the evidence type itself is external_confirmation)
        // can declare externally_confirmed; this case must not be falsely reported.
        let relayed = envelope(
            ProducerKind::Tool,
            EvidenceType::ExternalConfirmation,
            TrustLevel::ExternallyConfirmed,
            VerificationStatus::Verified,
        );
        assert!(!TrustPolicy::is_trust_escalation(&relayed));
    }

    #[test]
    fn failed_verification_cannot_assert_a_trust_level() {
        // When verification fails, the policy value is unverified; any higher declaration is self-attestation
        let forged = envelope(
            ProducerKind::Tool,
            EvidenceType::ToolResult,
            TrustLevel::SelfReported,
            VerificationStatus::Failed,
        );
        assert!(TrustPolicy::is_trust_escalation(&forged));
    }
}

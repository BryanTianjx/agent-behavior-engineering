//! Evidence Envelope.

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId};

use crate::integrity::IntegrityError;
use crate::trust::TrustLevel;

/// Evidence type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceType {
    /// Agent self-report (lowest trustworthiness).
    AgentSelfReport,
    /// Runtime observation.
    RuntimeObservation,
    /// Tool result.
    ToolResult,
    /// External system confirmation.
    ExternalConfirmation,
    /// Human approval.
    HumanApproval,
    /// Test result.
    TestResult,
}

impl EvidenceType {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            EvidenceType::AgentSelfReport => "agent_self_report",
            EvidenceType::RuntimeObservation => "runtime_observation",
            EvidenceType::ToolResult => "tool_result",
            EvidenceType::ExternalConfirmation => "external_confirmation",
            EvidenceType::HumanApproval => "human_approval",
            EvidenceType::TestResult => "test_result",
        }
    }

    /// Parses a machine-readable name.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "agent_self_report" => Some(EvidenceType::AgentSelfReport),
            "runtime_observation" => Some(EvidenceType::RuntimeObservation),
            "tool_result" => Some(EvidenceType::ToolResult),
            "external_confirmation" => Some(EvidenceType::ExternalConfirmation),
            "human_approval" => Some(EvidenceType::HumanApproval),
            "test_result" => Some(EvidenceType::TestResult),
            _ => None,
        }
    }
}

/// Producer kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProducerKind {
    /// Agent self-report.
    Agent,
    /// Runtime.
    Runtime,
    /// Tool.
    Tool,
    /// External system.
    ExternalSystem,
    /// Human.
    Human,
    /// Test framework.
    TestHarness,
}

impl ProducerKind {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            ProducerKind::Agent => "agent",
            ProducerKind::Runtime => "runtime",
            ProducerKind::Tool => "tool",
            ProducerKind::ExternalSystem => "external_system",
            ProducerKind::Human => "human",
            ProducerKind::TestHarness => "test_harness",
        }
    }

    /// Parses a machine-readable name.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "agent" => Some(ProducerKind::Agent),
            "runtime" => Some(ProducerKind::Runtime),
            "tool" => Some(ProducerKind::Tool),
            "external_system" => Some(ProducerKind::ExternalSystem),
            "human" => Some(ProducerKind::Human),
            "test_harness" => Some(ProducerKind::TestHarness),
            _ => None,
        }
    }
}

/// Verification status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStatus {
    /// Unverified.
    Unverified,
    /// Verified.
    Verified,
    /// Verification failed.
    Failed,
    /// Cannot be verified.
    Inconclusive,
}

/// Evidence Envelope.
///
/// The structure corresponds to ABE-ENG-001 §7.3. The envelope itself **does not** mean ABE has verified the authenticity of the payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceEnvelope {
    /// Evidence identifier (idempotent deduplication key).
    pub evidence_id: StableId,
    /// Evidence type.
    pub evidence_type: EvidenceType,
    /// Producer.
    pub producer: String,
    /// Producer kind.
    pub producer_kind: ProducerKind,
    /// Owning execution.
    pub execution_id: StableId,
    /// Owning attempt (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_id: Option<StableId>,
    /// Owning tool call (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<StableId>,
    /// Associated behavior element reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub behavior_element_refs: Vec<String>,
    /// Observation timestamp (RFC 3339).
    pub observed_at: String,
    /// Correlation key.
    pub correlation_id: String,
    /// Evidence source reference.
    pub source_ref: String,
    /// Integrity digest.
    pub integrity_digest: Digest,
    /// Trust level **declared by the producer**.
    ///
    /// This is the producer's claim. The consumer's effective level is derived
    /// from the verification receipt (or, without one, from the trust policy),
    /// and the two are compared to detect a trust escalation.
    pub trust_level: TrustLevel,
    /// Verification status.
    pub verification_status: VerificationStatus,
    /// Producer identity claimed by the producer and verified (or not) by the consumer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer_identity: Option<crate::trust::ProducerIdentity>,
    /// Whether the producer **claims** that the consumer authenticated this
    /// producer identity.
    ///
    /// This is a producer-writable marker: it is recorded, never trusted. A
    /// consumer decides with its own
    /// [`crate::verification::VerificationReceipt`, which cannot be
    /// deserialized from producer input.
    #[serde(default)]
    pub consumer_verified: bool,
    /// The producer **claims** this effective trust level.
    ///
    /// Producer-writable marker: it is recorded, never trusted. The consumer's
    /// level comes from the verification receipt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_trust_level: Option<TrustLevel>,
    /// Payload media type.
    pub payload_media_type: String,
    /// Payload reference.
    pub payload_ref: String,
}

impl EvidenceEnvelope {
    /// Constructs an evidence envelope.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        evidence_id: StableId,
        evidence_type: EvidenceType,
        producer: impl Into<String>,
        producer_kind: ProducerKind,
        execution_id: StableId,
        observed_at: impl Into<String>,
        correlation_id: impl Into<String>,
        source_ref: impl Into<String>,
        integrity_digest: Digest,
    ) -> Self {
        Self {
            evidence_id,
            evidence_type,
            producer: producer.into(),
            producer_kind,
            execution_id,
            attempt_id: None,
            tool_call_id: None,
            behavior_element_refs: Vec::new(),
            observed_at: observed_at.into(),
            correlation_id: correlation_id.into(),
            source_ref: source_ref.into(),
            integrity_digest,
            trust_level: TrustLevel::Unverified,
            verification_status: VerificationStatus::Unverified,
            producer_identity: None,
            consumer_verified: false,
            effective_trust_level: None,
            payload_media_type: "application/json".to_string(),
            payload_ref: String::new(),
        }
    }

    /// Validates whether a given payload is consistent with the declared `integrity_digest`.
    ///
    /// The envelope itself does not prove the payload is authentic — only by obtaining the payload bytes and recomputing the digest
    /// can one determine whether the declaration matches the content (ABE-ENG-001 §7.3, §11).
    ///
    /// Returns `Ok(())` when the recomputed digest matches the declaration,
    /// or an [`IntegrityError`] describing the specific failure (missing,
    /// malformed, unsupported-algorithm, or mismatch). This lets consumers
    /// distinguish error types rather than collapsing everything to a boolean.
    pub fn verify_integrity(&self, payload: &[u8]) -> Result<(), IntegrityError> {
        crate::integrity::verify_integrity(self, payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(integrity_digest: Digest) -> EvidenceEnvelope {
        EvidenceEnvelope::new(
            StableId::new("ev-1").expect("valid id"),
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            StableId::new("exec-1").expect("valid id"),
            "2026-11-28T10:00:00Z",
            "tc-1",
            "tool://tc-1",
            integrity_digest,
        )
    }

    #[test]
    fn matching_payload_passes_integrity_check() {
        let payload = br#"{"result":"ok"}"#;
        let envelope = envelope(Digest::of_bytes(payload));
        assert!(envelope.verify_integrity(payload).is_ok());
    }

    #[test]
    fn tampered_payload_fails_integrity_check() {
        let envelope = envelope(Digest::of_str(r#"{"result":"ok"}"#));
        assert!(envelope
            .verify_integrity(br#"{"result":"tampered"}"#)
            .is_err());
    }
}

//! Canonical signed-claim form (ABE-REV-019 / Issue #112).
//!
//! The bytes covered by the producer signature must be canonical, otherwise
//! two semantically identical claims can be signed differently, and a
//! signature can be replayed across claim variants. The canonical form is:
//!
//! - **versioned**: the version tag [§CANONICAL_VERSION§] is the first line,
//!   so a signature produced under a different canonical version is rejected
//!   instead of being silently accepted;
//! - **domain separated**: the domain prefix [§CANONICAL_DOMAIN§] is the very
//!   first line, so an ABE evidence signature can never be replayed as a
//!   signature over some other protocol's bytes;
//! - **deterministically ordered**: the fields appear in a fixed order, and
//!   §behavior_element_refs§ is **sorted**, so the reference order of the
//!   array does not change the signed bytes;
//! - **unambiguous**: every value is JSON-encoded, so a value containing a
//!   newline or a quote cannot forge a field boundary.
//!
//! The canonical bytes are covered by **both** the producer signature and the
//! consumer's digest (see [§crate::integrity::canonical_digest§]).

use serde::Serialize;

use crate::envelope::EvidenceEnvelope;

/// Version tag of the canonical signed-claim form.
pub const CANONICAL_VERSION: &str = "ABE-EVIDENCE-CANON-V1";

/// Domain separation prefix of the canonical signed-claim form.
pub const CANONICAL_DOMAIN: &str = "abe.dev/evidence-envelope";

/// Errors raised while building the canonical signed-claim bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CanonicalError {
    /// The envelope declares no producer identity, so there is no signing key
    /// to bind into the canonical form.
    MissingProducerIdentity,
}

impl std::fmt::Display for CanonicalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CanonicalError::MissingProducerIdentity => {
                write!(f, "the envelope declares no producer identity")
            }
        }
    }
}

impl std::error::Error for CanonicalError {}

/// Builds the canonical bytes covered by the producer signature.
///
/// The bytes are a newline-delimited §key=value§ document; the values are
/// JSON-encoded, which makes the encoding unambiguous and the order fixed.
/// The signature itself is **not** part of the canonical bytes (it cannot be),
/// and neither are the consumer-derived fields (§consumer_verified§,
/// §effective_trust_level§): those are not producer facts.
pub fn canonical_signed_bytes(envelope: &EvidenceEnvelope) -> Result<Vec<u8>, CanonicalError> {
    let identity = envelope
        .producer_identity
        .as_ref()
        .ok_or(CanonicalError::MissingProducerIdentity)?;

    let mut out: Vec<u8> = Vec::with_capacity(512);
    out.extend_from_slice(CANONICAL_DOMAIN.as_bytes());
    out.push(b'\n');
    out.extend_from_slice(CANONICAL_VERSION.as_bytes());
    out.push(b'\n');

    push_field(&mut out, "evidence_id", envelope.evidence_id.as_str());
    push_field(&mut out, "evidence_type", envelope.evidence_type.as_str());
    push_field(&mut out, "producer", &envelope.producer);
    push_field(&mut out, "producer_kind", envelope.producer_kind.as_str());
    push_field(&mut out, "execution_id", envelope.execution_id.as_str());
    push_optional_field(
        &mut out,
        "attempt_id",
        envelope.attempt_id.as_ref().map(|id| id.as_str()),
    );
    push_optional_field(
        &mut out,
        "tool_call_id",
        envelope.tool_call_id.as_ref().map(|id| id.as_str()),
    );

    // The reference order of the array must not change the signed bytes.
    let mut refs: Vec<&str> = envelope
        .behavior_element_refs
        .iter()
        .map(|reference| reference.as_str())
        .collect();
    refs.sort_unstable();
    let refs_json = serde_json::to_string(&refs).expect("a string slice always serialises");
    push_raw(&mut out, "behavior_element_refs", &refs_json);

    push_field(&mut out, "observed_at", &envelope.observed_at);
    push_field(&mut out, "correlation_id", &envelope.correlation_id);
    push_field(&mut out, "source_ref", &envelope.source_ref);
    push_field(
        &mut out,
        "integrity_digest",
        envelope.integrity_digest.as_str(),
    );
    push_field(&mut out, "payload_media_type", &envelope.payload_media_type);
    push_field(&mut out, "payload_ref", &envelope.payload_ref);
    push_field(&mut out, "key_id", &identity.key_id);
    push_raw(&mut out, "key_version", &identity.key_version.to_string());
    push_optional_field(
        &mut out,
        "algorithm",
        identity.signature_algorithm.as_deref(),
    );

    Ok(out)
}

/// The canonical bytes as a UTF-8 string (for logging and diagnostics).
pub fn canonical_signed_string(envelope: &EvidenceEnvelope) -> Result<String, CanonicalError> {
    canonical_signed_bytes(envelope).map(|bytes| {
        String::from_utf8(bytes).expect("canonical bytes are built from UTF-8 fragments")
    })
}

fn push_field(out: &mut Vec<u8>, key: &str, value: &str) {
    push_raw(
        out,
        key,
        &serde_json::to_string(value).expect("a string always serialises"),
    );
}

fn push_optional_field(out: &mut Vec<u8>, key: &str, value: Option<&str>) {
    match value {
        Some(value) => push_field(out, key, value),
        None => push_raw(out, key, "null"),
    }
}

fn push_raw(out: &mut Vec<u8>, key: &str, encoded_value: &str) {
    out.extend_from_slice(key.as_bytes());
    out.push(b'=');
    out.extend_from_slice(encoded_value.as_bytes());
    out.push(b'\n');
}

/// The canonical form of a claim, as a serializable value (diagnostics only).
#[derive(Serialize)]
pub struct CanonicalSummary<'a> {
    /// Domain separation prefix.
    pub domain: &'static str,
    /// Canonical version tag.
    pub version: &'static str,
    /// Evidence identifier.
    pub evidence_id: &'a str,
    /// Execution identifier.
    pub execution_id: &'a str,
    /// Sorted behavior element references.
    pub behavior_element_refs: Vec<&'a str>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{EvidenceType, ProducerKind};
    use abe_core::{Digest, StableId};

    fn envelope() -> EvidenceEnvelope {
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev-canon").expect("valid id"),
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            StableId::new("exec-canon").expect("valid id"),
            "2026-12-20T00:00:00Z",
            "tc-1",
            "tool://tc-1",
            Digest::of_str("payload"),
        );
        envelope.payload_media_type = "application/json".to_string();
        envelope.payload_ref = "payload-1".to_string();
        envelope.behavior_element_refs =
            vec!["action:zeta".to_string(), "action:alpha".to_string()];
        envelope.producer_identity = Some(crate::trust::ProducerIdentity::unauthenticated(
            "key:test", 1,
        ));
        envelope
    }

    #[test]
    fn canonical_bytes_start_with_domain_and_version() {
        let bytes = canonical_signed_bytes(&envelope()).expect("canonical bytes");
        let text = String::from_utf8(bytes).expect("utf-8");
        assert!(text.starts_with(CANONICAL_DOMAIN));
        assert!(text.contains(CANONICAL_VERSION));
    }

    #[test]
    fn reference_order_does_not_change_the_canonical_bytes() {
        let mut first = envelope();
        first.behavior_element_refs = vec!["a".to_string(), "b".to_string()];
        let mut second = envelope();
        second.behavior_element_refs = vec!["b".to_string(), "a".to_string()];
        assert_eq!(
            canonical_signed_bytes(&first).expect("canonical bytes"),
            canonical_signed_bytes(&second).expect("canonical bytes"),
            "the reference order must not change the signed bytes"
        );
    }

    #[test]
    fn missing_producer_identity_is_rejected() {
        let mut envelope = envelope();
        envelope.producer_identity = None;
        assert_eq!(
            canonical_signed_bytes(&envelope).unwrap_err(),
            CanonicalError::MissingProducerIdentity
        );
    }
}

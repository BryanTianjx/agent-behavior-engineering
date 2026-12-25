//! Evidence payload integrity verification (ABE-AUD-002-F01, Issue #4).
//!
//! Evidence consumers must not trust a producer-supplied digest without
//! recomputing it over the actual canonical payload. This module provides
//! the consumer-side verification primitive: [`verify_integrity`] recomputes
//! the SHA-256 digest over the payload bytes and compares it with the
//! envelope's declared `integrity_digest`, returning a structured
//! [`IntegrityError`] that distinguishes missing, malformed,
//! unsupported-algorithm, and mismatch failures.
//!
//! ## Canonical serialization (ABE-ENG-001 §12.5)
//!
//! The integrity digest is computed as follows:
//!
//! - **Algorithm**: SHA-256 (fixed; [`DigestAlgorithm::Sha256`]).
//! - **Version**: 1.
//! - **Covered fields**: the raw payload bytes only. Envelope metadata
//!   (evidence_id, producer, trust_level, ...) is intentionally *not* covered
//!   by the digest; producer authentication and signature verification are a
//!   separate concern handled by [`TrustPolicy`] (see
//!   `crate::trust`).
//! - **Encoding**: lowercase hexadecimal, exactly 64 characters.
//!
//! The digest is recomputed at every Evidence consumption boundary and
//! compared with the envelope declaration. No consumer path relies solely
//! on a producer-provided digest.

use crate::canonical::canonical_signed_bytes;
use crate::envelope::EvidenceEnvelope;
use abe_core::{Digest, DigestAlgorithm};

/// Error returned when evidence payload integrity verification fails.
///
/// Each variant corresponds to a distinct failure mode that a consumer must
/// be able to distinguish, so that remediation and trust decisions can be
/// specific rather than generic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntegrityError {
    /// The envelope declares no integrity digest (empty string).
    MissingDigest,
    /// The declared digest is not a valid lowercase-hex SHA-256 digest
    /// (not exactly 64 hexadecimal characters).
    MalformedDigest,
    /// The declared digest's algorithm is not supported.
    ///
    /// The current implementation only supports SHA-256; this variant is
    /// future-proofing for algorithm agility.
    UnsupportedAlgorithm,
    /// The recomputed digest over the payload does not match the declared
    /// digest — the payload was altered after the envelope was produced,
    /// or the digest was computed over different bytes.
    Mismatch {
        /// The digest declared by the envelope.
        declared: Digest,
        /// The digest recomputed over the supplied payload bytes.
        actual: Digest,
    },
}

impl std::fmt::Display for IntegrityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IntegrityError::MissingDigest => {
                write!(f, "evidence envelope declares no integrity digest")
            }
            IntegrityError::MalformedDigest => {
                write!(
                    f,
                    "declared integrity digest is malformed (expected 64 lowercase hex chars)"
                )
            }
            IntegrityError::UnsupportedAlgorithm => {
                write!(f, "declared digest algorithm is not supported")
            }
            IntegrityError::Mismatch { declared, actual } => {
                write!(
                    f,
                    "payload digest mismatch: declared {}, actual {}",
                    declared, actual
                )
            }
        }
    }
}

impl std::error::Error for IntegrityError {}

const EXPECTED_HEX_LEN: usize = 64;

/// Recomputes the SHA-256 digest over `payload` and compares it with the
/// envelope's declared `integrity_digest`.
///
/// Returns `Ok(())` when the recomputed digest matches the declaration.
/// Returns an [`IntegrityError`] describing the specific failure when it
/// does not.
///
/// # Canonical form
///
/// - Algorithm: SHA-256 (fixed)
/// - Version: 1
/// - Covered fields: raw payload bytes only
/// - Encoding: lowercase hexadecimal, 64 characters
pub fn verify_integrity(envelope: &EvidenceEnvelope, payload: &[u8]) -> Result<(), IntegrityError> {
    let declared = &envelope.integrity_digest;

    // 1. Missing digest — the envelope declares nothing to verify against.
    if declared.as_str().is_empty() {
        return Err(IntegrityError::MissingDigest);
    }

    // 2. Malformed digest — must be exactly 64 lowercase hex characters.
    let digest_str = declared.as_str();
    if digest_str.len() != EXPECTED_HEX_LEN
        || !digest_str
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(IntegrityError::MalformedDigest);
    }

    // 3. Unsupported algorithm — only SHA-256 is recognized.
    if declared.algorithm() != DigestAlgorithm::Sha256 {
        return Err(IntegrityError::UnsupportedAlgorithm);
    }

    // 4. Mismatch — recompute over the actual payload bytes and compare.
    let actual = Digest::of_bytes(payload);
    if actual != *declared {
        return Err(IntegrityError::Mismatch {
            declared: declared.clone(),
            actual,
        });
    }

    Ok(())
}

/// The SHA-256 digest over the **canonical** signed-claim bytes of an envelope.
///
/// Unlike [`verify_integrity`], which covers the raw payload bytes, this
/// digest covers exactly the bytes the producer signed: the versioned,
/// domain-separated canonical claim (see [`crate::canonical`]). The consumer
/// uses it to record *what* it verified — the receipt's `payload_digest`.
pub fn canonical_digest(
    envelope: &EvidenceEnvelope,
) -> Result<Digest, crate::canonical::CanonicalError> {
    let bytes = canonical_signed_bytes(envelope)?;
    Ok(Digest::of_bytes(&bytes))
}

/// Convenience: whether an envelope carries a usable (non-empty, well-formed,
/// SHA-256) integrity digest declaration, without comparing against payload
/// bytes. Used by callers that only need to check declaration well-formedness.
pub fn has_well_formed_declaration(envelope: &EvidenceEnvelope) -> bool {
    let digest_str = envelope.integrity_digest.as_str();
    !digest_str.is_empty()
        && digest_str.len() == EXPECTED_HEX_LEN
        && digest_str
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && envelope.integrity_digest.algorithm() == DigestAlgorithm::Sha256
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{EvidenceEnvelope, EvidenceType, ProducerKind};
    use abe_core::StableId;

    fn envelope_with_digest(digest: Digest) -> EvidenceEnvelope {
        EvidenceEnvelope::new(
            StableId::new("ev-1").expect("valid id"),
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            StableId::new("exec-1").expect("valid id"),
            "2026-11-28T10:00:00Z",
            "tc-1",
            "tool://tc-1",
            digest,
        )
    }

    fn payload() -> Vec<u8> {
        br#"{"result":"ok"}"#.to_vec()
    }

    #[test]
    fn matching_payload_returns_ok() {
        let payload = payload();
        let envelope = envelope_with_digest(Digest::of_bytes(&payload));
        assert!(verify_integrity(&envelope, &payload).is_ok());
    }

    #[test]
    fn tampered_payload_returns_mismatch() {
        let payload = payload();
        let envelope = envelope_with_digest(Digest::of_bytes(&payload));
        let tampered = br#"{"result":"tampered"}"#;
        let err = verify_integrity(&envelope, tampered).unwrap_err();
        assert!(matches!(err, IntegrityError::Mismatch { .. }));
    }

    #[test]
    fn empty_digest_returns_missing() {
        let envelope = envelope_with_digest(Digest::from_raw(""));
        let err = verify_integrity(&envelope, &payload()).unwrap_err();
        assert_eq!(err, IntegrityError::MissingDigest);
    }

    #[test]
    fn wrong_length_digest_returns_malformed() {
        let envelope = envelope_with_digest(Digest::from_raw("deadbeef"));
        let err = verify_integrity(&envelope, &payload()).unwrap_err();
        assert_eq!(err, IntegrityError::MalformedDigest);
    }

    #[test]
    fn non_hex_digest_returns_malformed() {
        let bad = "g".repeat(EXPECTED_HEX_LEN);
        let envelope = envelope_with_digest(Digest::from_raw(&bad));
        let err = verify_integrity(&envelope, &payload()).unwrap_err();
        assert_eq!(err, IntegrityError::MalformedDigest);
    }

    #[test]
    fn uppercase_hex_digest_returns_malformed() {
        let bad = "A".repeat(EXPECTED_HEX_LEN);
        let envelope = envelope_with_digest(Digest::from_raw(&bad));
        let err = verify_integrity(&envelope, &payload()).unwrap_err();
        assert_eq!(err, IntegrityError::MalformedDigest);
    }

    #[test]
    fn nested_payload_mutation_detected() {
        let original = br#"{"outer":{"inner":"value"}}"#;
        let envelope = envelope_with_digest(Digest::of_bytes(original));
        let mutated = br#"{"outer":{"inner":"changed"}}"#;
        let err = verify_integrity(&envelope, mutated).unwrap_err();
        assert!(matches!(err, IntegrityError::Mismatch { .. }));
    }

    #[test]
    fn empty_payload_has_digest() {
        let payload = Vec::new();
        let envelope = envelope_with_digest(Digest::of_bytes(&payload));
        assert!(verify_integrity(&envelope, &payload).is_ok());
    }

    #[test]
    fn boundary_size_payload() {
        let payload = vec![0u8; 1024 * 1024]; // 1 MiB
        let envelope = envelope_with_digest(Digest::of_bytes(&payload));
        assert!(verify_integrity(&envelope, &payload).is_ok());
    }

    #[test]
    fn canonical_equivalent_formatting_is_distinct() {
        // Canonical-equivalent JSON formatting (different whitespace) produces
        // different bytes, hence a different digest — this is by design: the
        // digest covers exact bytes, not logical equivalence.
        let pretty = br#"{
  "result": "ok"
}"#;
        let compact = br#"{"result":"ok"}"#;
        let envelope = envelope_with_digest(Digest::of_bytes(compact));
        assert!(verify_integrity(&envelope, compact).is_ok());
        let err = verify_integrity(&envelope, pretty).unwrap_err();
        assert!(matches!(err, IntegrityError::Mismatch { .. }));
    }

    #[test]
    fn mismatch_error_carries_declared_and_actual() {
        let payload = payload();
        let envelope = envelope_with_digest(Digest::of_bytes(&payload));
        let err = verify_integrity(&envelope, br#"{"x":1}"#).unwrap_err();
        match err {
            IntegrityError::Mismatch { declared, actual } => {
                assert_eq!(declared, Digest::of_bytes(&payload));
                assert_eq!(actual, Digest::of_bytes(br#"{"x":1}"#));
            }
            other => panic!("expected Mismatch, got {other:?}"),
        }
    }

    #[test]
    fn has_well_formed_declaration_detects_valid() {
        let envelope = envelope_with_digest(Digest::of_bytes(&payload()));
        assert!(has_well_formed_declaration(&envelope));
    }

    #[test]
    fn has_well_formed_declaration_rejects_empty() {
        let envelope = envelope_with_digest(Digest::from_raw(""));
        assert!(!has_well_formed_declaration(&envelope));
    }

    #[test]
    fn integrity_error_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<IntegrityError>();
    }
}

//! Consumer-side cryptographic evidence verification (ABE-REV-016 / Issue #47).
//!
//! The existing [`crate::trust::TrustPolicy::effective_trust_at`] treats
//! `signature_valid` / `signature_verified_by` as metadata. This module adds
//! the missing consumer-side primitive: an Ed25519 signature over a canonical
//! claim of the envelope metadata, verified against a local trust anchor ring,
//! with key version/revocation/expiry checks, payload integrity, and replay
//! protection. Trust elevation requires a [`VerifiedEvidence`] produced here;
//! producer-asserted booleans are not sufficient.
//!
//! ## Signed coverage
//!
//! The signature covers every metadata field the consumer relies on:
//! evidence ID, type, producer, producer kind, execution/attempt/tool-call IDs,
//! behavior refs, observed timestamp, correlation ID, source reference,
//! integrity digest, payload media type/ref, and the signing key ID/version/
//! algorithm. It intentionally excludes `producer_identity.authenticated`,
//! `signature_valid`, `signature_verified_by`,
//! `signature_verification_method`, `consumer_verified`, and
//! `effective_trust_level`: those are consumer-derived and must not be
//! producer-controlled.
//!
//! ## Canonical bytes
//!
//! [`SignedClaim`] is serialized with `serde_json` (fixed struct order, no
//! map iteration). The producer signs exactly those bytes; the consumer
//! reconstructs the same claim from the envelope and verifies. The payload
//! bytes themselves are covered by the envelope's SHA-256
//! [`crate::integrity::IntegrityError`] mechanism when supplied.
//!
//! ## Trust anchor ring
//!
//! A ring is JSON:
//!
//! ```json
//! {"keys":[
//!   {"key_id":"key:prod-1","key_version":1,"algorithm":"Ed25519",
//!    "public_key_hex":"<64 hex chars>","expires_at":null,"revoked":false}
//! ]}
//! ```
//!
//! The ring is trusted configuration (not producer input). A key is usable
//! only when its ID/version matches, it is not revoked, its full RFC 3339
//! expiry is after the verification clock, and the algorithm is Ed25519.
//!
//! ## Replay
//!
//! [`Verifier`] keeps an in-memory evidence-ID cache with a 24h TTL. A second
//! verification of the same evidence ID is rejected as [`VerificationError::Replay`].
//! Durable deployments should back this with a shared store; the API uses one
//! verifier per process.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::envelope::EvidenceEnvelope;
use crate::integrity::IntegrityError;
use crate::trust::{is_expired_rfc3339, ProducerIdentity, TrustLevel, TrustPolicy};
use abe_core::Digest;

/// Verifier identifier recorded in every receipt.
pub const VERIFIER_ID: &str = "abe-evidence/ed25519";
const ALGORITHM: &str = "Ed25519";
const REPLAY_TTL_SECS: i64 = 24 * 60 * 60;

/// Errors returned by the verifier. All variants fail closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerificationError {
    /// No producer identity or signature is present.
    MissingSignature,
    /// The key ID/version is not in the trust ring.
    UnknownKey { key_id: String, key_version: u64 },
    /// The key ID exists with a different key version.
    KeyVersionMismatch {
        key_id: String,
        expected: u64,
        found: u64,
    },
    /// The key has been revoked.
    KeyRevoked { key_id: String, key_version: u64 },
    /// The key expired at the verification clock, or the expiry is malformed.
    KeyExpired {
        key_id: String,
        key_version: u64,
        expires_at: String,
    },
    /// The envelope/algorithm is not supported.
    UnsupportedAlgorithm(String),
    /// The anchor public key is malformed.
    InvalidKey,
    /// The signature is missing, malformed, or does not verify.
    InvalidSignature,
    /// The payload does not match the envelope integrity digest.
    IntegrityMismatch(String),
    /// The evidence ID has already been verified within the replay window.
    Replay { evidence_id: String },
    /// The envelope/key ring is malformed.
    MalformedEnvelope(String),
    /// The trust ring JSON is malformed.
    MalformedKeyRing(String),
}

impl VerificationError {
    /// Stable machine-readable code for API/CLI responses.
    pub fn code(&self) -> &'static str {
        match self {
            VerificationError::MissingSignature => "missing_signature",
            VerificationError::UnknownKey { .. } => "unknown_key",
            VerificationError::KeyVersionMismatch { .. } => "key_version_mismatch",
            VerificationError::KeyRevoked { .. } => "key_revoked",
            VerificationError::KeyExpired { .. } => "key_expired",
            VerificationError::UnsupportedAlgorithm(_) => "unsupported_algorithm",
            VerificationError::InvalidKey => "invalid_key",
            VerificationError::InvalidSignature => "invalid_signature",
            VerificationError::IntegrityMismatch(_) => "integrity_mismatch",
            VerificationError::Replay { .. } => "replay",
            VerificationError::MalformedEnvelope(_) => "malformed_envelope",
            VerificationError::MalformedKeyRing(_) => "malformed_key_ring",
        }
    }
}

impl std::fmt::Display for VerificationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerificationError::MissingSignature => {
                write!(f, "evidence has no producer signature")
            }
            VerificationError::UnknownKey {
                key_id,
                key_version,
            } => write!(f, "unknown signing key {key_id} version {key_version}"),
            VerificationError::KeyVersionMismatch {
                key_id,
                expected,
                found,
            } => write!(
                f,
                "key {key_id} is version {found}, envelope requires version {expected}"
            ),
            VerificationError::KeyRevoked {
                key_id,
                key_version,
            } => {
                write!(f, "key {key_id} version {key_version} is revoked")
            }
            VerificationError::KeyExpired {
                key_id,
                key_version,
                expires_at,
            } => write!(
                f,
                "key {key_id} version {key_version} expired at {expires_at}"
            ),
            VerificationError::UnsupportedAlgorithm(algorithm) => {
                write!(f, "unsupported signature algorithm {algorithm}")
            }
            VerificationError::InvalidKey => write!(f, "trust anchor public key is invalid"),
            VerificationError::InvalidSignature => {
                write!(f, "signature is missing, malformed, or invalid")
            }
            VerificationError::IntegrityMismatch(detail) => {
                write!(f, "payload integrity mismatch: {detail}")
            }
            VerificationError::Replay { evidence_id } => {
                write!(f, "evidence {evidence_id} was already verified (replay)")
            }
            VerificationError::MalformedEnvelope(detail) => {
                write!(f, "malformed evidence envelope: {detail}")
            }
            VerificationError::MalformedKeyRing(detail) => {
                write!(f, "malformed trust anchor ring: {detail}")
            }
        }
    }
}

impl std::error::Error for VerificationError {}

/// A trusted signing key (public portion).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TrustAnchor {
    pub key_id: String,
    pub key_version: u64,
    pub algorithm: String,
    /// Hex-encoded Ed25519 verifying key (32 bytes / 64 hex chars).
    pub public_key_hex: String,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub revoked: bool,
}

/// A local trust anchor ring. This is configuration, not producer input.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TrustRing {
    pub keys: Vec<TrustAnchor>,
}

impl TrustRing {
    /// Parse a ring from JSON text.
    pub fn parse(ring: &str) -> Result<Self, VerificationError> {
        serde_json::from_str(ring).map_err(|e| VerificationError::MalformedKeyRing(e.to_string()))
    }

    /// Parse a ring from a file.
    pub fn from_path(path: &str) -> Result<Self, VerificationError> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| VerificationError::MalformedKeyRing(e.to_string()))?;
        Self::parse(&raw)
    }

    fn resolve(&self, key_id: &str, key_version: u64) -> Result<&TrustAnchor, VerificationError> {
        if let Some(anchor) = self
            .keys
            .iter()
            .find(|key| key.key_id == key_id && key.key_version == key_version)
        {
            return Ok(anchor);
        }
        if let Some(anchor) = self.keys.iter().find(|key| key.key_id == key_id) {
            return Err(VerificationError::KeyVersionMismatch {
                key_id: key_id.to_string(),
                expected: key_version,
                found: anchor.key_version,
            });
        }
        Err(VerificationError::UnknownKey {
            key_id: key_id.to_string(),
            key_version,
        })
    }
}

/// The metadata covered by the signature.
#[derive(Serialize)]
struct SignedClaim<'a> {
    evidence_id: &'a str,
    evidence_type: &'a str,
    producer: &'a str,
    producer_kind: &'a str,
    execution_id: &'a str,
    attempt_id: Option<&'a str>,
    tool_call_id: Option<&'a str>,
    behavior_element_refs: &'a [String],
    observed_at: &'a str,
    correlation_id: &'a str,
    source_ref: &'a str,
    integrity_digest: &'a str,
    payload_media_type: &'a str,
    payload_ref: &'a str,
    key_id: &'a str,
    key_version: u64,
    algorithm: &'a str,
}

impl<'a> SignedClaim<'a> {
    fn from_envelope(envelope: &'a EvidenceEnvelope) -> Option<Self> {
        let identity = envelope.producer_identity.as_ref()?;
        Some(Self {
            evidence_id: envelope.evidence_id.as_str(),
            evidence_type: envelope.evidence_type.as_str(),
            producer: &envelope.producer,
            producer_kind: envelope.producer_kind.as_str(),
            execution_id: envelope.execution_id.as_str(),
            attempt_id: envelope.attempt_id.as_ref().map(|id| id.as_str()),
            tool_call_id: envelope.tool_call_id.as_ref().map(|id| id.as_str()),
            behavior_element_refs: &envelope.behavior_element_refs,
            observed_at: &envelope.observed_at,
            correlation_id: &envelope.correlation_id,
            source_ref: &envelope.source_ref,
            integrity_digest: envelope.integrity_digest.as_str(),
            payload_media_type: &envelope.payload_media_type,
            payload_ref: &envelope.payload_ref,
            key_id: &identity.key_id,
            key_version: identity.key_version,
            algorithm: identity.signature_algorithm.as_deref().unwrap_or(""),
        })
    }
}

/// Sign an envelope with an Ed25519 key, replacing any previous producer
/// identity/signature. This is the producer-side helper; production producers
/// should use their own key custody and call this only over the canonical claim.
pub fn sign_envelope(
    envelope: &mut EvidenceEnvelope,
    key_id: &str,
    key_version: u64,
    signing_key: &SigningKey,
) -> Result<(), VerificationError> {
    {
        let identity = envelope
            .producer_identity
            .get_or_insert_with(|| ProducerIdentity::unauthenticated(key_id, key_version));
        *identity = ProducerIdentity {
            key_id: key_id.to_string(),
            key_version,
            signature: None,
            signature_algorithm: Some(ALGORITHM.to_string()),
            expires_at: None,
            revoked: false,
            authenticated: false,
            signature_valid: false,
            signature_verified_by: None,
            signature_verification_method: None,
        };
    }

    let claim = SignedClaim::from_envelope(envelope).ok_or(VerificationError::MissingSignature)?;
    let bytes = serde_json::to_vec(&claim)
        .map_err(|e| VerificationError::MalformedEnvelope(e.to_string()))?;
    let signature = signing_key.sign(&bytes);
    if let Some(identity) = envelope.producer_identity.as_mut() {
        identity.signature = Some(hex::encode(signature.to_bytes()));
    }
    Ok(())
}

/// A successfully verified envelope plus the consumer's receipt.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerifiedEvidence {
    /// The envelope with consumer-derived identity/trust fields populated.
    pub envelope: EvidenceEnvelope,
    /// Consumer-issued receipt (not producer-controlled).
    pub receipt: VerificationReceipt,
}

impl VerifiedEvidence {
    /// Trust level after consumer verification.
    pub fn trust_level(&self) -> TrustLevel {
        self.receipt.trust_level
    }
}

/// Consumer-issued verification receipt.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerificationReceipt {
    pub evidence_id: String,
    pub key_id: String,
    pub key_version: u64,
    pub algorithm: String,
    pub verifier: String,
    pub verified_at_unix: i64,
    pub trust_level: TrustLevel,
    /// Whether payload bytes were supplied and matched the integrity digest.
    pub integrity_verified: bool,
    /// SHA-256 over the canonical signed claim (hex).
    pub envelope_digest: String,
}

#[derive(Default, Debug)]
struct ReplayCache {
    seen: HashMap<String, i64>,
}

impl ReplayCache {
    fn check_and_insert(&mut self, evidence_id: &str, now: i64) -> bool {
        if let Some(first) = self.seen.get(evidence_id) {
            if now - *first < REPLAY_TTL_SECS {
                return false;
            }
        }
        self.seen.insert(evidence_id.to_string(), now);
        true
    }
}

/// Consumer-side verifier with an in-memory replay cache.
#[derive(Clone, Debug)]
pub struct Verifier {
    ring: Arc<TrustRing>,
    replay: Arc<Mutex<ReplayCache>>,
}

impl Verifier {
    pub fn new(ring: TrustRing) -> Self {
        Self {
            ring: Arc::new(ring),
            replay: Arc::new(Mutex::new(ReplayCache::default())),
        }
    }

    /// Verify an envelope, optionally with the payload bytes it commits to.
    ///
    /// `now` is the verification clock (unix seconds). Pass a deterministic
    /// value in tests and in deployments with a trusted clock; do not use a
    /// producer timestamp for expiry/revocation decisions.
    pub fn verify_at(
        &self,
        envelope: &EvidenceEnvelope,
        payload: Option<&[u8]>,
        now: i64,
    ) -> Result<VerifiedEvidence, VerificationError> {
        let identity = envelope
            .producer_identity
            .as_ref()
            .ok_or(VerificationError::MissingSignature)?;
        let signature_hex = identity
            .signature
            .as_deref()
            .ok_or(VerificationError::MissingSignature)?;

        let anchor = self.ring.resolve(&identity.key_id, identity.key_version)?;
        if !anchor.algorithm.eq_ignore_ascii_case(ALGORITHM) {
            return Err(VerificationError::UnsupportedAlgorithm(
                anchor.algorithm.clone(),
            ));
        }
        if anchor.revoked {
            return Err(VerificationError::KeyRevoked {
                key_id: identity.key_id.clone(),
                key_version: identity.key_version,
            });
        }
        if let Some(expires_at) = &anchor.expires_at {
            if is_expired_rfc3339(expires_at, now) {
                return Err(VerificationError::KeyExpired {
                    key_id: identity.key_id.clone(),
                    key_version: identity.key_version,
                    expires_at: expires_at.clone(),
                });
            }
        }

        if let Some(payload) = payload {
            envelope
                .verify_integrity(payload)
                .map_err(|err| match err {
                    IntegrityError::MissingDigest
                    | IntegrityError::MalformedDigest
                    | IntegrityError::UnsupportedAlgorithm => {
                        VerificationError::IntegrityMismatch(err.to_string())
                    }
                    IntegrityError::Mismatch { .. } => {
                        VerificationError::IntegrityMismatch(err.to_string())
                    }
                })?;
        }

        let claim =
            SignedClaim::from_envelope(envelope).ok_or(VerificationError::MissingSignature)?;
        let canonical = serde_json::to_vec(&claim)
            .map_err(|e| VerificationError::MalformedEnvelope(e.to_string()))?;

        let signature_bytes =
            hex::decode(signature_hex).map_err(|_| VerificationError::InvalidSignature)?;
        let signature = Signature::from_slice(&signature_bytes)
            .map_err(|_| VerificationError::InvalidSignature)?;
        let public_bytes =
            hex::decode(&anchor.public_key_hex).map_err(|_| VerificationError::InvalidKey)?;
        let public_key: [u8; 32] = public_bytes
            .as_slice()
            .try_into()
            .map_err(|_| VerificationError::InvalidKey)?;
        let verifying_key =
            VerifyingKey::from_bytes(&public_key).map_err(|_| VerificationError::InvalidKey)?;
        verifying_key
            .verify_strict(&canonical, &signature)
            .map_err(|_| VerificationError::InvalidSignature)?;

        let evidence_id = envelope.evidence_id.to_string();
        let mut replay = self.replay.lock().unwrap_or_else(|e| e.into_inner());
        if !replay.check_and_insert(&evidence_id, now) {
            return Err(VerificationError::Replay { evidence_id });
        }
        drop(replay);

        let verified_identity = ProducerIdentity {
            key_id: identity.key_id.clone(),
            key_version: identity.key_version,
            signature: Some(signature_hex.to_string()),
            signature_algorithm: Some(ALGORITHM.to_string()),
            expires_at: anchor.expires_at.clone(),
            revoked: false,
            authenticated: true,
            signature_valid: true,
            signature_verified_by: Some(VERIFIER_ID.to_string()),
            signature_verification_method: Some(ALGORITHM.to_string()),
        };
        let mut verified_envelope = envelope.clone();
        verified_envelope.producer_identity = Some(verified_identity.clone());
        verified_envelope.consumer_verified = true;
        let trust_level = TrustPolicy::effective_trust_at(
            envelope.producer_kind,
            envelope.evidence_type,
            envelope.verification_status,
            &verified_identity,
            now,
        );
        verified_envelope.effective_trust_level = Some(trust_level);

        let receipt = VerificationReceipt {
            evidence_id,
            key_id: identity.key_id.clone(),
            key_version: identity.key_version,
            algorithm: ALGORITHM.to_string(),
            verifier: VERIFIER_ID.to_string(),
            verified_at_unix: now,
            trust_level,
            integrity_verified: payload.is_some(),
            envelope_digest: Digest::of_bytes(&canonical).as_str().to_string(),
        };

        Ok(VerifiedEvidence {
            envelope: verified_envelope,
            receipt,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{EvidenceType, ProducerKind, VerificationStatus};
    use abe_core::StableId;

    fn signing_key() -> SigningKey {
        SigningKey::from_bytes(&[42u8; 32])
    }

    fn ring_for(
        signing: &SigningKey,
        key_id: &str,
        version: u64,
        expires_at: Option<&str>,
        revoked: bool,
        algorithm: &str,
    ) -> TrustRing {
        let verifying = VerifyingKey::from(signing);
        let value = serde_json::json!({
            "keys": [{
                "key_id": key_id,
                "key_version": version,
                "algorithm": algorithm,
                "public_key_hex": hex::encode(verifying.to_bytes()),
                "expires_at": expires_at,
                "revoked": revoked,
            }]
        });
        TrustRing::parse(&value.to_string()).expect("test ring parses")
    }

    fn envelope() -> EvidenceEnvelope {
        let payload = br#"{"ok":true}"#;
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev-rev016").expect("evidence id"),
            EvidenceType::ExternalConfirmation,
            "external-system",
            ProducerKind::ExternalSystem,
            StableId::new("exec-rev016").expect("execution id"),
            "2026-12-16T00:00:00Z",
            "corr-rev016",
            "src://test/rev016",
            Digest::of_bytes(payload),
        );
        envelope.payload_media_type = "application/json".to_string();
        envelope.payload_ref = "payload-1".to_string();
        envelope.verification_status = VerificationStatus::Verified;
        envelope
    }

    const NOW: i64 = 1_765_000_000;

    fn signed(signing: &SigningKey, key_id: &str, version: u64) -> EvidenceEnvelope {
        let mut envelope = envelope();
        sign_envelope(&mut envelope, key_id, version, signing).expect("sign");
        envelope
    }

    #[test]
    fn valid_signature_verifies_and_elevates_trust() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let envelope = signed(&signing, "key:test", 1);
        let payload = br#"{"ok":true}"#;

        let verified = Verifier::new(ring)
            .verify_at(&envelope, Some(payload), NOW)
            .expect("valid signature must verify");

        assert_eq!(verified.receipt.verifier, VERIFIER_ID);
        assert_eq!(verified.receipt.key_id, "key:test");
        assert_eq!(verified.receipt.key_version, 1);
        assert_eq!(verified.receipt.algorithm, ALGORITHM);
        assert!(verified.receipt.integrity_verified);
        assert_eq!(verified.trust_level(), TrustLevel::ExternallyConfirmed);
        assert_eq!(
            verified.envelope.effective_trust_level,
            Some(TrustLevel::ExternallyConfirmed)
        );
        assert!(verified.envelope.consumer_verified);
        let identity = verified
            .envelope
            .producer_identity
            .as_ref()
            .expect("identity");
        assert!(identity.authenticated);
        assert!(identity.signature_valid);
        assert_eq!(identity.signature_verified_by.as_deref(), Some(VERIFIER_ID));
        assert_eq!(
            identity.signature_verification_method.as_deref(),
            Some(ALGORITHM)
        );
        assert_eq!(verified.receipt.envelope_digest.len(), 64);
    }

    #[test]
    fn tampered_metadata_fails_signature() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let mut envelope = signed(&signing, "key:test", 1);
        envelope.producer = "evil-producer".to_string();
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("tampered metadata must fail");
        assert_eq!(err, VerificationError::InvalidSignature);
    }

    #[test]
    fn tampered_signature_fails() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let mut envelope = signed(&signing, "key:test", 1);
        let identity = envelope.producer_identity.as_mut().unwrap();
        let signature = identity.signature.as_mut().unwrap();
        let last = signature.pop().expect("non-empty signature");
        signature.push(if last == 'f' { 'e' } else { 'f' });
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("tampered signature must fail");
        assert_eq!(err, VerificationError::InvalidSignature);
    }

    #[test]
    fn revoked_key_fails_closed() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, true, ALGORITHM);
        let envelope = signed(&signing, "key:test", 1);
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("revoked key must fail");
        assert!(matches!(err, VerificationError::KeyRevoked { .. }));
    }

    #[test]
    fn expired_key_fails_closed() {
        let signing = signing_key();
        let ring = ring_for(
            &signing,
            "key:test",
            1,
            Some("2020-01-01T00:00:00Z"),
            false,
            ALGORITHM,
        );
        let envelope = signed(&signing, "key:test", 1);
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("expired key must fail");
        assert!(matches!(err, VerificationError::KeyExpired { .. }));
    }

    #[test]
    fn malformed_expiry_fails_closed() {
        let signing = signing_key();
        let ring = ring_for(
            &signing,
            "key:test",
            1,
            Some("not-a-timestamp"),
            false,
            ALGORITHM,
        );
        let envelope = signed(&signing, "key:test", 1);
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("malformed expiry must fail");
        assert!(matches!(err, VerificationError::KeyExpired { .. }));
    }

    #[test]
    fn wrong_key_version_fails_closed() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 2, None, false, ALGORITHM);
        let envelope = signed(&signing, "key:test", 1);
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("wrong version must fail");
        assert!(matches!(err, VerificationError::KeyVersionMismatch { .. }));
    }

    #[test]
    fn unknown_key_fails_closed() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:other", 1, None, false, ALGORITHM);
        let envelope = signed(&signing, "key:test", 1);
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("unknown key must fail");
        assert!(matches!(err, VerificationError::UnknownKey { .. }));
    }

    #[test]
    fn wrong_public_key_fails_closed() {
        let signing = signing_key();
        let other = SigningKey::from_bytes(&[43u8; 32]);
        let ring = ring_for(&other, "key:test", 1, None, false, ALGORITHM);
        let envelope = signed(&signing, "key:test", 1);
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("wrong public key must fail");
        assert_eq!(err, VerificationError::InvalidSignature);
    }

    #[test]
    fn unsupported_algorithm_fails_closed() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, "RS256");
        let envelope = signed(&signing, "key:test", 1);
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("unsupported algorithm must fail");
        assert!(matches!(err, VerificationError::UnsupportedAlgorithm(_)));
    }

    #[test]
    fn replay_is_rejected() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let envelope = signed(&signing, "key:test", 1);
        let verifier = Verifier::new(ring);
        verifier
            .verify_at(&envelope, None, NOW)
            .expect("first verification");
        let err = verifier
            .verify_at(&envelope, None, NOW)
            .expect_err("replay must fail");
        assert!(matches!(err, VerificationError::Replay { .. }));
    }

    #[test]
    fn payload_mismatch_fails_closed() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let envelope = signed(&signing, "key:test", 1);
        let err = Verifier::new(ring)
            .verify_at(&envelope, Some(&br#"{"ok":false}"#[..]), NOW)
            .expect_err("payload mismatch must fail");
        assert!(matches!(err, VerificationError::IntegrityMismatch(_)));
    }

    #[test]
    fn missing_signature_fails_closed() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let mut envelope = envelope();
        sign_envelope(&mut envelope, "key:test", 1, &signing).expect("sign");
        envelope.producer_identity.as_mut().unwrap().signature = None;
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("missing signature must fail");
        assert_eq!(err, VerificationError::MissingSignature);
    }

    #[test]
    fn producer_asserted_flags_without_signature_do_not_elevate() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let mut envelope = envelope();
        // Producer/self-asserted flags and no signature.
        envelope.producer_identity = Some(ProducerIdentity {
            key_id: "key:test".to_string(),
            key_version: 1,
            signature: None,
            signature_algorithm: Some(ALGORITHM.to_string()),
            expires_at: None,
            revoked: false,
            authenticated: true,
            signature_valid: true,
            signature_verified_by: Some("producer".to_string()),
            signature_verification_method: Some(ALGORITHM.to_string()),
        });
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("asserted flags without a real signature must fail");
        assert_eq!(err, VerificationError::MissingSignature);
    }

    #[test]
    fn malformed_trust_ring_fails_closed() {
        let err = TrustRing::parse("{ not json").expect_err("malformed ring must fail");
        assert!(matches!(err, VerificationError::MalformedKeyRing(_)));
    }

    #[test]
    fn unsigned_envelope_without_identity_fails_closed() {
        let ring = ring_for(&signing_key(), "key:test", 1, None, false, ALGORITHM);
        let envelope = envelope();
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("missing identity must fail");
        assert_eq!(err, VerificationError::MissingSignature);
    }
}

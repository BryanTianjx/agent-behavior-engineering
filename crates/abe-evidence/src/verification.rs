//! Consumer-side cryptographic evidence verification (ABE-REV-016 / Issue #47,
//! ABE-REV-019 / Issue #112).
//!
//! This module is the **only** place where an evidence trust level can be
//! established. The producer's own claims — `consumer_verified`,
//! `effective_trust_level`, `signature_valid`, `signature_verified_by`,
//! `signature_verification_method`, `authenticated` — are declarative only:
//! they are recorded, never trusted.
//!
//! ## The receipt
//!
//! A verification produces a [`VerificationReceipt`]. The receipt deliberately
//! does **not** implement `serde::Deserialize`: a producer cannot turn a JSON
//! document into a receipt, so "verified" can only ever be asserted by the
//! consumer's own verifier. The receipt binds the evidence to the execution it
//! was verified for, the key that signed it, the clock that was used and the
//! digest of the exact bytes that were verified.
//!
//! ## Signed coverage
//!
//! The signature covers the **canonical** claim bytes (see
//! [`crate::canonical`]): a version tag, a domain separation prefix, a fixed
//! field order and **sorted** `behavior_element_refs`. The canonical bytes
//! therefore cannot be produced by any other protocol, cannot be reordered
//! without changing the signature, and are covered by the consumer's digest as
//! well as by the producer's signature.
//!
//! ## Trust anchor ring
//!
//! A ring is JSON:
//!
//! ```json
//! {"keys":[
//!   {"key_id":"key:prod-1","key_version":1,"algorithm":"Ed25519",
//!    "public_key_hex":"<64 hex chars>","expires_at":null,"revoked":false,
//!    "producer_kind":"external_system"}
//! ]}
//! ```
//!
//! The ring is trusted configuration (not producer input). A key is usable
//! only when its ID/version matches, it is not revoked, its full RFC 3339
//! expiry is after the verification clock, and the algorithm is Ed25519. When
//! the anchor pins a `producer_kind`, an envelope claiming a different kind is
//! rejected: the producer kind is then a consumer-verified fact, not a
//! producer-writable one.
//!
//! ## Replay
//!
//! Replay protection is keyed by **(execution, tool call, evidence)** — not by
//! the evidence id alone — and is abstracted behind the [`ReplayGuard`] trait,
//! whose `check_and_insert` is atomic: a check-then-insert race cannot admit
//! a duplicate. The default implementation is in-memory with a 24h TTL;
//! durable deployments should supply their own guard.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::canonical::canonical_signed_bytes;
use crate::clock::TrustClock;
use crate::envelope::{EvidenceEnvelope, ProducerKind};
use crate::integrity::IntegrityError;
use crate::trust::{is_expired_rfc3339, ProducerIdentity, TrustLevel, TrustPolicy};
use abe_core::{Digest, Error};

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
    /// The envelope/key ring is not supported.
    UnsupportedAlgorithm(String),
    /// The anchor public key is malformed.
    InvalidKey,
    /// The signature is missing, malformed, or does not verify.
    InvalidSignature,
    /// The payload does not match the envelope integrity digest.
    IntegrityMismatch(String),
    /// The evidence was already verified within the replay window.
    Replay { evidence_id: String },
    /// The envelope/key ring is malformed.
    MalformedEnvelope(String),
    /// The trust ring JSON is malformed.
    MalformedKeyRing(String),
    /// The envelope claims a producer kind the trust anchor does not allow.
    ProducerKindMismatch {
        /// The producer kind claimed by the envelope.
        claimed: String,
        /// The producer kind the trust anchor pins.
        expected: String,
    },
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
            VerificationError::ProducerKindMismatch { .. } => "producer_kind_mismatch",
        }
    }
}

impl fmt::Display for VerificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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
            VerificationError::ProducerKindMismatch { claimed, expected } => write!(
                f,
                "envelope claims producer kind {claimed} but the trust anchor allows {expected}"
            ),
        }
    }
}

impl std::error::Error for VerificationError {}

/// A trusted signing key (public portion).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TrustAnchor {
    /// Key identifier.
    pub key_id: String,
    /// Key version, for rotation.
    pub key_version: u64,
    /// Signature algorithm.
    pub algorithm: String,
    /// Hex-encoded Ed25519 verifying key (32 bytes / 64 hex chars).
    pub public_key_hex: String,
    /// RFC 3339 expiry; `None` means no expiry recorded.
    #[serde(default)]
    pub expires_at: Option<String>,
    /// Whether the key is revoked.
    #[serde(default)]
    pub revoked: bool,
    /// The producer kind this key is allowed to speak for.
    ///
    /// This is **consumer configuration**, not a producer claim: when it is
    /// set, an envelope claiming a different producer kind is rejected.
    #[serde(default)]
    pub producer_kind: Option<ProducerKind>,
}

/// A local trust anchor ring. This is configuration, not producer input.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TrustRing {
    /// The anchored keys.
    pub keys: Vec<TrustAnchor>,
}

impl TrustRing {
    /// Parse a ring from JSON text.
    pub fn parse(ring: &str) -> Result<Self, VerificationError> {
        serde_json::from_str(ring).map_err(|e| VerificationError::MalformedKeyRing(e.to_string()))
    }

    /// Parse a ring from a file.
    ///
    /// A missing or unreadable file is a typed error (`MalformedKeyRing`), so
    /// a missing trust root fails closed instead of degrading into "no anchor
    /// configured, therefore everything is fine".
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

    let bytes = canonical_signed_bytes(envelope)
        .map_err(|e| VerificationError::MalformedEnvelope(e.to_string()))?;
    let signature = signing_key.sign(&bytes);
    if let Some(identity) = envelope.producer_identity.as_mut() {
        identity.signature = Some(hex::encode(signature.to_bytes()));
    }
    Ok(())
}

/// A successfully verified envelope plus the consumer's receipt.
///
/// The receipt cannot be deserialized from producer input, so this struct can
/// only be produced by a consumer-side verifier.
#[derive(Clone, Debug, Serialize)]
pub struct VerifiedEvidence {
    /// The envelope with consumer-derived identity fields populated.
    pub envelope: EvidenceEnvelope,
    /// Consumer-issued receipt (not producer-controlled).
    pub receipt: VerificationReceipt,
}

impl VerifiedEvidence {
    /// Trust level after consumer verification.
    pub fn trust_level(&self) -> TrustLevel {
        self.receipt.trust_level()
    }
}

/// Consumer-issued verification receipt.
///
/// The receipt is the only carrier of a consumer-derived trust decision, and it
/// deliberately does **not** implement `serde::Deserialize`: a producer cannot
/// turn a JSON document into a receipt. The fields are private, so the only
/// way to obtain one is to run the consumer's verifier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VerificationReceipt {
    evidence_id: String,
    execution_id: String,
    tool_call_id: Option<String>,
    key_id: String,
    key_version: u64,
    algorithm: String,
    trust_level: TrustLevel,
    verified_at_unix: i64,
    clock_source: String,
    payload_digest: String,
    verifier: String,
    integrity_verified: bool,
}

impl VerificationReceipt {
    /// The evidence this receipt was issued for.
    pub fn evidence_id(&self) -> &str {
        &self.evidence_id
    }

    /// The execution this receipt is bound to.
    pub fn execution_id(&self) -> &str {
        &self.execution_id
    }

    /// The tool call this receipt is bound to (if any).
    pub fn tool_call_id(&self) -> Option<&str> {
        self.tool_call_id.as_deref()
    }

    /// The key that produced the verified signature.
    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    /// The version of the key that produced the verified signature.
    pub fn key_version(&self) -> u64 {
        self.key_version
    }

    /// The signature algorithm that was verified.
    pub fn algorithm(&self) -> &str {
        &self.algorithm
    }

    /// The trust level the consumer established.
    pub fn trust_level(&self) -> TrustLevel {
        self.trust_level
    }

    /// The verification instant (unix seconds).
    pub fn verified_at_unix(&self) -> i64 {
        self.verified_at_unix
    }

    /// The clock source the verification instant was read from.
    pub fn clock_source(&self) -> &str {
        &self.clock_source
    }

    /// The SHA-256 digest (hex) of the canonical bytes that were verified.
    pub fn payload_digest(&self) -> &str {
        &self.payload_digest
    }

    /// The verifier that issued this receipt.
    pub fn verifier(&self) -> &str {
        &self.verifier
    }

    /// Whether payload bytes were supplied and matched the integrity digest.
    pub fn integrity_verified(&self) -> bool {
        self.integrity_verified
    }
}

/// The replay-protection key: one piece of evidence, in one execution, for one
/// tool call.
///
/// Keying on the evidence id alone would let the same evidence be presented
/// under a different execution; the execution and the tool call are part of
/// the identity of the evidence.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ReplayKey {
    /// The execution the evidence belongs to.
    pub execution_id: String,
    /// The tool call the evidence belongs to (empty when the envelope has none).
    pub tool_call_id: String,
    /// The evidence identifier.
    pub evidence_id: String,
}

impl ReplayKey {
    /// Builds a replay key.
    pub fn new(
        execution_id: impl Into<String>,
        tool_call_id: impl Into<String>,
        evidence_id: impl Into<String>,
    ) -> Self {
        Self {
            execution_id: execution_id.into(),
            tool_call_id: tool_call_id.into(),
            evidence_id: evidence_id.into(),
        }
    }
}

/// A replay guard: rejects evidence that was already accepted.
///
/// The `check_and_insert` operation must be **atomic**: a check-then-insert
/// race would otherwise admit the same evidence twice.
pub trait ReplayGuard: Send + Sync {
    /// Checks whether `key` was already seen and records it in one step.
    ///
    /// Returns `true` when the key was not seen before (the caller may
    /// proceed) and `false` when it was seen inside the replay window (the
    /// caller must reject).
    fn check_and_insert(&self, key: &ReplayKey, now: i64) -> bool;
}

/// The default in-memory replay guard (24h TTL).
#[derive(Debug, Default)]
pub struct InMemoryReplayGuard {
    seen: Mutex<HashMap<ReplayKey, i64>>,
}

impl ReplayGuard for InMemoryReplayGuard {
    fn check_and_insert(&self, key: &ReplayKey, now: i64) -> bool {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(first) = seen.get(key) {
            if now - *first < REPLAY_TTL_SECS {
                return false;
            }
        }
        seen.insert(key.clone(), now);
        true
    }
}

/// A persistent replay guard backed by SQLite.
///
/// Replay keys are stored in a `replay_seen` table keyed by
/// `(execution_id, tool_call_id, evidence_id)`. The first-accepted timestamp
/// is kept so that, after the replay TTL elapses, a key may be reused (the
/// same semantics as [`InMemoryReplayGuard`], but surviving service restarts).
///
/// `check_and_insert` is atomic: a single `INSERT ... OR IGNORE` statement
/// both tests for prior existence and records the key, and the whole
/// operation is serialized by an internal mutex, so a concurrent double
/// accept can never slip through. Surviving `Verifier` drops / service
/// restarts, because the rows live on disk.
#[derive(Debug)]
pub struct SqliteReplayGuard {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteReplayGuard {
    /// Open (or create) the replay database at `path` and prepare its table.
    pub fn new(path: &Path) -> Result<Self, Error> {
        let conn = Connection::open(path)
            .map_err(|e| Error::Other(format!("cannot open replay database {path:?}: {e}")))?;
        Self::init(conn)
    }

    /// Open an ephemeral in-memory replay database (useful for tests).
    pub fn in_memory() -> Result<Self, Error> {
        let conn = Connection::open_in_memory()
            .map_err(|e| Error::Other(format!("cannot open in-memory replay database: {e}")))?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, Error> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS replay_seen (\n
                 execution_id TEXT NOT NULL,\n
                 tool_call_id TEXT NOT NULL,\n
                 evidence_id TEXT NOT NULL,\n
                 first_seen INTEGER NOT NULL,\n
                 PRIMARY KEY (execution_id, tool_call_id, evidence_id)\n
             );",
        )
        .map_err(|e| Error::Other(format!("cannot initialize replay database: {e}")))?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }
}

impl ReplayGuard for SqliteReplayGuard {
    fn check_and_insert(&self, key: &ReplayKey, now: i64) -> bool {
        let conn = self.conn.lock().expect("replay database lock poisoned");
        // Try to insert the key. If the row already existed, SQLite ignored
        // the insert and changes() == 0; the key may only be reused once the
        // replay TTL has elapsed.
        let inserted = conn
            .execute(
                "INSERT OR IGNORE INTO replay_seen (execution_id, tool_call_id, evidence_id, first_seen)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    key.execution_id,
                    key.tool_call_id,
                    key.evidence_id,
                    now
                ],
            )
            .map(|changes| changes == 1)
            .unwrap_or(false); // fail-closed on any database error
        if inserted {
            return true;
        }
        let first_seen: Option<i64> = conn
            .query_row(
                "SELECT first_seen FROM replay_seen
                 WHERE execution_id = ?1 AND tool_call_id = ?2 AND evidence_id = ?3",
                params![key.execution_id, key.tool_call_id, key.evidence_id],
                |row| row.get(0),
            )
            .ok()
            .flatten();
        match first_seen {
            Some(first) if now - first < REPLAY_TTL_SECS => false,
            // TTL elapsed (or row unexpectedly missing): refresh and admit.
            _ => conn
                .execute(
                    "INSERT OR REPLACE INTO replay_seen (execution_id, tool_call_id, evidence_id, first_seen)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        key.execution_id,
                        key.tool_call_id,
                        key.evidence_id,
                        now
                    ],
                )
                .is_ok(),
        }
    }
}

/// Object-safe consumer-side verification entry point.
///
/// The conformance consumer depends on this trait rather than on the concrete
/// [`Verifier`], so that the trust decision always comes from a consumer-side
/// verifier and never from the producer's own fields.
pub trait EvidenceVerifier: Send + Sync {
    /// Verify an envelope at the given verification instant (unix seconds).
    fn verify(
        &self,
        envelope: &EvidenceEnvelope,
        payload: Option<&[u8]>,
        now: i64,
    ) -> Result<VerifiedEvidence, VerificationError>;

    /// Verify an envelope against an injected clock.
    fn verify_with_clock(
        &self,
        envelope: &EvidenceEnvelope,
        payload: Option<&[u8]>,
        clock: &dyn TrustClock,
    ) -> Result<VerifiedEvidence, VerificationError> {
        self.verify(envelope, payload, clock.now_unix())
    }
}

/// A clock that always reports the same instant (used by `verify_at`).
struct FixedTrustClock(i64);

impl TrustClock for FixedTrustClock {
    fn now_unix(&self) -> i64 {
        self.0
    }

    fn source(&self) -> &'static str {
        "injected"
    }
}

/// Consumer-side verifier with a replay guard.
#[derive(Clone)]
pub struct Verifier {
    ring: Arc<TrustRing>,
    replay: Arc<dyn ReplayGuard>,
}

impl fmt::Debug for Verifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Verifier")
            .field("ring", &self.ring)
            .field("replay", &"<replay guard>")
            .finish()
    }
}

impl Verifier {
    /// Builds a verifier over a trust ring, using the default in-memory replay
    /// guard.
    pub fn new(ring: TrustRing) -> Self {
        Self::with_replay_guard(ring, Arc::new(InMemoryReplayGuard::default()))
    }

    /// Builds a verifier over a trust ring with an explicit replay guard.
    pub fn with_replay_guard(ring: TrustRing, replay: Arc<dyn ReplayGuard>) -> Self {
        Self {
            ring: Arc::new(ring),
            replay,
        }
    }

    /// Builds a verifier over a trust ring with a persistent SQLite replay
    /// guard, so replay decisions survive `Verifier` drops and service
    /// restarts (P1-03).
    pub fn new_persistent(ring: TrustRing, path: &Path) -> Result<Self, Error> {
        Ok(Self::with_replay_guard(
            ring,
            Arc::new(SqliteReplayGuard::new(path)?),
        ))
    }

    /// The trust ring this verifier trusts.
    pub fn ring(&self) -> &TrustRing {
        &self.ring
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
        self.verify_with_clock(envelope, payload, &FixedTrustClock(now))
    }

    /// Verify an envelope against an injected clock.
    ///
    /// The clock is the single source of time for every validity decision in
    /// this call: key expiry, revocation and the receipt's verification
    /// instant all use the same reading.
    pub fn verify_with_clock(
        &self,
        envelope: &EvidenceEnvelope,
        payload: Option<&[u8]>,
        clock: &dyn TrustClock,
    ) -> Result<VerifiedEvidence, VerificationError> {
        let now = clock.now_unix();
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
        // The trust anchor pins which producer kind this key may speak for:
        // the producer kind is a consumer-verified fact, not a producer claim.
        if let Some(expected) = anchor.producer_kind {
            if expected != envelope.producer_kind {
                return Err(VerificationError::ProducerKindMismatch {
                    claimed: envelope.producer_kind.as_str().to_string(),
                    expected: expected.as_str().to_string(),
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

        let canonical = canonical_signed_bytes(envelope)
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

        let evidence_id = envelope.evidence_id.as_str().to_string();
        let replay_key = ReplayKey::new(
            envelope.execution_id.as_str(),
            envelope
                .tool_call_id
                .as_ref()
                .map(|id| id.as_str())
                .unwrap_or_default(),
            evidence_id.clone(),
        );
        if !self.replay.check_and_insert(&replay_key, now) {
            return Err(VerificationError::Replay { evidence_id });
        }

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

        // The consumer-derived trust level: the policy value for the
        // consumer-verified producer kind, capped by the policy.
        let verified_kind = anchor.producer_kind.unwrap_or(envelope.producer_kind);
        let trust_level = TrustPolicy::evaluate(
            verified_kind,
            envelope.evidence_type,
            envelope.verification_status,
        );

        let receipt = VerificationReceipt {
            evidence_id: evidence_id.clone(),
            execution_id: envelope.execution_id.as_str().to_string(),
            tool_call_id: envelope
                .tool_call_id
                .as_ref()
                .map(|id| id.as_str().to_string()),
            key_id: identity.key_id.clone(),
            key_version: identity.key_version,
            algorithm: ALGORITHM.to_string(),
            trust_level,
            verified_at_unix: now,
            clock_source: clock.source().to_string(),
            payload_digest: Digest::of_bytes(&canonical).as_str().to_string(),
            verifier: VERIFIER_ID.to_string(),
            integrity_verified: payload.is_some(),
        };

        Ok(VerifiedEvidence {
            envelope: verified_envelope,
            receipt,
        })
    }
}

impl EvidenceVerifier for Verifier {
    fn verify(
        &self,
        envelope: &EvidenceEnvelope,
        payload: Option<&[u8]>,
        now: i64,
    ) -> Result<VerifiedEvidence, VerificationError> {
        self.verify_at(envelope, payload, now)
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

    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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

    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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

    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn signed(signing: &SigningKey, key_id: &str, version: u64) -> EvidenceEnvelope {
        let mut envelope = envelope();
        sign_envelope(&mut envelope, key_id, version, signing).expect("sign");
        envelope
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn valid_signature_verifies_and_elevates_trust() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let envelope = signed(&signing, "key:test", 1);
        let payload = br#"{"ok":true}"#;

        let verified = Verifier::new(ring)
            .verify_at(&envelope, Some(payload), NOW)
            .expect("valid signature must verify");

        assert_eq!(verified.receipt.verifier(), VERIFIER_ID);
        assert_eq!(verified.receipt.key_id(), "key:test");
        assert_eq!(verified.receipt.key_version(), 1);
        assert_eq!(verified.receipt.algorithm(), ALGORITHM);
        assert!(verified.receipt.integrity_verified());
        assert_eq!(verified.trust_level(), TrustLevel::ExternallyConfirmed);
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
        assert_eq!(verified.receipt.payload_digest().len(), 64);
    }

    /// The receipt binds the evidence to the execution and the tool call it was
    /// verified for.
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn receipt_binds_execution_and_tool_call() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let mut envelope = signed(&signing, "key:test", 1);
        envelope.tool_call_id = Some(StableId::new("tc-1").expect("valid id"));
        // Re-sign: the tool call is part of the canonical bytes.
        sign_envelope(&mut envelope, "key:test", 1, &signing).expect("sign");

        let verified = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect("valid signature must verify");
        assert_eq!(
            verified.receipt.evidence_id(),
            envelope.evidence_id.as_str()
        );
        assert_eq!(
            verified.receipt.execution_id(),
            envelope.execution_id.as_str()
        );
        assert_eq!(verified.receipt.tool_call_id(), Some("tc-1"));
        assert_eq!(verified.receipt.clock_source(), "injected");
        assert_eq!(verified.receipt.verified_at_unix(), NOW);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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

    /// The execution id is covered by the canonical bytes, so moving the
    /// evidence to another execution invalidates the signature.
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn moving_evidence_to_another_execution_fails_the_signature() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let mut envelope = signed(&signing, "key:test", 1);
        envelope.execution_id = StableId::new("exec-other").expect("valid id");
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("cross-execution replay must fail");
        assert_eq!(err, VerificationError::InvalidSignature);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn unsupported_algorithm_fails_closed() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, "RS256");
        let envelope = signed(&signing, "key:test", 1);
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("unsupported algorithm must fail");
        assert!(matches!(err, VerificationError::UnsupportedAlgorithm(_)));
    }

    /// A trust anchor that pins the producer kind makes the producer kind a
    /// consumer-verified fact.
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn producer_kind_mismatch_fails_closed() {
        let signing = signing_key();
        let verifying = VerifyingKey::from(&signing);
        let ring = TrustRing::parse(
            &serde_json::json!({
                "keys": [{
                    "key_id": "key:test",
                    "key_version": 1,
                    "algorithm": ALGORITHM,
                    "public_key_hex": hex::encode(verifying.to_bytes()),
                    "expires_at": null,
                    "revoked": false,
                    "producer_kind": "tool",
                }]
            })
            .to_string(),
        )
        .expect("test ring parses");
        let mut envelope = signed(&signing, "key:test", 1);
        envelope.producer_kind = ProducerKind::ExternalSystem;
        sign_envelope(&mut envelope, "key:test", 1, &signing).expect("sign");
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("a foreign producer kind must fail");
        assert!(matches!(
            err,
            VerificationError::ProducerKindMismatch { .. }
        ));
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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

    /// The replay key is scoped to the execution: the same evidence id under a
    /// different execution is a different key.
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn replay_key_is_scoped_to_the_execution() {
        let signing = signing_key();
        let ring = ring_for(&signing, "key:test", 1, None, false, ALGORITHM);
        let envelope = signed(&signing, "key:test", 1);
        let verifier = Verifier::new(ring);
        verifier
            .verify_at(&envelope, None, NOW)
            .expect("first verification");
        let mut other = envelope.clone();
        other.execution_id = StableId::new("exec-other").expect("valid id");
        // The execution id is signed, so the signature no longer matches.
        let err = verifier
            .verify_at(&other, None, NOW)
            .expect_err("the moved evidence must be rejected");
        assert_eq!(err, VerificationError::InvalidSignature);
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    #[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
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
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn malformed_trust_ring_fails_closed() {
        let err = TrustRing::parse("{ not json").expect_err("malformed ring must fail");
        assert!(matches!(err, VerificationError::MalformedKeyRing(_)));
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn unsigned_envelope_without_identity_fails_closed() {
        let ring = ring_for(&signing_key(), "key:test", 1, None, false, ALGORITHM);
        let envelope = envelope();
        let err = Verifier::new(ring)
            .verify_at(&envelope, None, NOW)
            .expect_err("missing identity must fail");
        assert_eq!(err, VerificationError::MissingSignature);
    }

    fn replay_db_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("abe-sqlite-replay-{name}.db"))
    }

    #[test]
    fn sqlite_replay_guard_rejects_duplicate_within_ttl() {
        let path = replay_db_path("dup");
        let _ = std::fs::remove_file(&path);
        let guard = SqliteReplayGuard::new(&path).expect("open replay db");
        let key = ReplayKey::new("exec-1", "tc-1", "ev-1");
        assert!(
            guard.check_and_insert(&key, NOW),
            "first insert must be admitted"
        );
        assert!(
            !guard.check_and_insert(&key, NOW),
            "duplicate within TTL must be rejected"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// P1-03: replay decisions must survive a `Verifier` drop / service
    /// restart because the rows live on disk.
    #[test]
    fn sqlite_replay_guard_survives_restart() {
        let path = replay_db_path("restart");
        let _ = std::fs::remove_file(&path);
        let key = ReplayKey::new("exec-1", "tc-1", "ev-1");
        {
            let guard = SqliteReplayGuard::new(&path).expect("open replay db");
            assert!(
                guard.check_and_insert(&key, NOW),
                "first insert must be admitted"
            );
        } // guard dropped, rows persist on disk
        let guard2 = SqliteReplayGuard::new(&path).expect("reopen replay db");
        assert!(
            !guard2.check_and_insert(&key, NOW),
            "duplicate must be rejected after restart"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sqlite_replay_guard_ttl_expiry_allows_reuse() {
        let path = replay_db_path("ttl");
        let _ = std::fs::remove_file(&path);
        let guard = SqliteReplayGuard::new(&path).expect("open replay db");
        let key = ReplayKey::new("exec-1", "tc-1", "ev-1");
        assert!(
            guard.check_and_insert(&key, NOW),
            "first insert must be admitted"
        );
        assert!(
            !guard.check_and_insert(&key, NOW),
            "duplicate within TTL must be rejected"
        );
        let later = NOW + REPLAY_TTL_SECS + 1;
        assert!(
            guard.check_and_insert(&key, later),
            "expired key must be admitted again"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sqlite_replay_guard_different_keys_independent() {
        let path = replay_db_path("independent");
        let _ = std::fs::remove_file(&path);
        let guard = SqliteReplayGuard::new(&path).expect("open replay db");
        let key_a = ReplayKey::new("exec-1", "tc-1", "ev-a");
        let key_b = ReplayKey::new("exec-1", "tc-1", "ev-b");
        assert!(guard.check_and_insert(&key_a, NOW), "key a admitted");
        assert!(guard.check_and_insert(&key_b, NOW), "key b admitted");
        assert!(
            !guard.check_and_insert(&key_a, NOW),
            "key a duplicate rejected"
        );
        assert!(
            !guard.check_and_insert(&key_b, NOW),
            "key b duplicate rejected"
        );
        let _ = std::fs::remove_file(&path);
    }
}

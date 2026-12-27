//! `abe-evidence` — evidence envelopes and trust / integrity / correlation validation.
//!
//! Constraints (ABE-ENG-001 §5, §11):
//! - this crate **does not** forge or elevate evidence trust levels;
//! - trust levels must be jointly determined by trusted-source policy, signature / verification mechanisms, and verification results;
//! - agent self-reports must be clearly distinguished from runtime observations, external system confirmations, and human approvals.
//!
//! REV-019: the **consumer** is the only source of trust. A trust level above
//! `SelfReported` requires a [`verification::VerificationReceipt`], which can
//! only be produced by the consumer's own verifier — the receipt deliberately
//! does not implement `serde::Deserialize`. The producer's own markers
//! (`consumer_verified`, `effective_trust_level`, `signature_valid`,
//! `signature_verified_by`, `signature_verification_method`) are
//! declarative: they are recorded, never trusted.

#![forbid(unsafe_code)]

pub mod binding;
pub mod canonical;
pub mod clock;
pub mod envelope;
pub mod integrity;
pub mod trust;
pub mod verification;

pub use binding::{BindingGap, EvidenceRequirementBinding};
pub use canonical::{canonical_signed_bytes, CanonicalError, CANONICAL_DOMAIN, CANONICAL_VERSION};
pub use clock::{SystemTrustClock, TrustClock};
pub use envelope::{EvidenceEnvelope, EvidenceType, ProducerKind, VerificationStatus};
pub use integrity::{canonical_digest, IntegrityError};
pub use trust::{TrustLevel, TrustPolicy};
pub use verification::{
    sign_envelope, EvidenceVerifier, InMemoryReplayGuard, ReplayGuard, ReplayKey,
    SqliteReplayGuard, TrustAnchor, TrustRing, VerificationError, VerificationReceipt,
    VerifiedEvidence, Verifier,
};

/// Re-export of the Ed25519 implementation used by the evidence verifier.
///
/// Downstream crates (producers, conformance consumers, the CLI) need the
/// signing key type to produce or to test evidence; re-exporting it here keeps
/// the dependency in one place instead of forcing every crate to depend on
/// `ed25519-dalek` directly.
pub use ed25519_dalek;

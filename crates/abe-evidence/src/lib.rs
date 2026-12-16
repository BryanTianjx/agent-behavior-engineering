//! `abe-evidence` — evidence envelopes and trust / integrity / correlation validation.
//!
//! Constraints (ABE-ENG-001 §5, §11):
//! - this crate **does not** forge or elevate evidence trust levels;
//! - trust levels must be jointly determined by trusted-source policy, signature / verification mechanisms, and verification results;
//! - agent self-reports must be clearly distinguished from runtime observations, external system confirmations, and human approvals.

#![forbid(unsafe_code)]

pub mod binding;
pub mod envelope;
pub mod integrity;
pub mod trust;
pub mod verification;

pub use binding::{BindingGap, EvidenceRequirementBinding};
pub use envelope::{EvidenceEnvelope, EvidenceType, ProducerKind, VerificationStatus};
pub use integrity::IntegrityError;
pub use trust::{TrustLevel, TrustPolicy};
pub use verification::{
    sign_envelope, VerificationError, VerificationReceipt, VerifiedEvidence, Verifier,
};

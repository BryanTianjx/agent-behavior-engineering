//! Evidence trust levels and trust policy.

use serde::{Deserialize, Serialize};

use crate::clock::TrustClock;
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

    /// Whether the declared `trust_level` exceeds the trust level the consumer
    /// has actually established (`consumer_level`).
    ///
    /// This is the **consumer-derived** escalation check: the ceiling is not
    /// derived from the producer's own `producer_kind` / `evidence_type`
    /// declaration, but from what the consumer verified. A producer that claims
    /// `producer_kind = external_system` together with
    /// `trust_level = externally_confirmed` therefore does not get to pick its
    /// own ceiling: without a consumer receipt the established level stays at
    /// or below `SelfReported`, and the claim is flagged.
    pub fn is_trust_escalation_against(
        envelope: &EvidenceEnvelope,
        consumer_level: TrustLevel,
    ) -> bool {
        envelope.trust_level > consumer_level
    }

    /// The trust level the consumer grants to an envelope **without** an
    /// independent verification.
    ///
    /// Only the reference runtime's own observations are trusted by policy
    /// (`RuntimeObserved` — the runtime produces them inside the trust
    /// boundary), and only when the runtime carries a producer identity that
    /// the consumer can bind to a trusted reference instance. A bare
    /// `producer_kind = Runtime` claim is not proof of runtime identity:
    /// without an identity, the envelope stays at `Unverified`. Everything
    /// else is at most the producer's own claim (`SelfReported`) until a
    /// consumer receipt proves more.
    pub fn unverified_policy_level(envelope: &EvidenceEnvelope) -> TrustLevel {
        match envelope.producer_kind {
            ProducerKind::Runtime => {
                if envelope.producer_identity.is_some() {
                    TrustLevel::RuntimeObserved
                } else {
                    TrustLevel::Unverified
                }
            }
            _ => TrustLevel::SelfReported,
        }
    }

    /// Whether the envelope carries a **verification claim** that the consumer
    /// must substantiate (a producer identity, or the producer-asserted
    /// `consumer_verified` / `effective_trust_level` markers).
    ///
    /// Reading the claim is not trusting it: the claim only tells the consumer
    /// that there is something to verify.
    pub fn claims_verification(envelope: &EvidenceEnvelope) -> bool {
        envelope.producer_identity.is_some()
            || envelope.consumer_verified
            || envelope.effective_trust_level.is_some()
    }

    /// Effective trust level decided by the consumer at an injected clock `now`
    /// (unix seconds), not by the producer's self-declaration.
    ///
    /// Fail-closed: a level above `SelfReported` requires a
    /// [`crate::verification::VerificationReceipt`] issued by the consumer's
    /// verifier. The producer's own metadata (`signature_valid`,
    /// `signature_verified_by`, `signature_verification_method`,
    /// `producer_identity.authenticated`) is **declarative only**: it can
    /// never raise the level on its own and it is not evidence that the
    /// producer was ever verified.
    ///
    /// * a revoked / expired / unauthenticated identity → `Unverified`;
    /// * a receipt bound to this evidence, this execution and this key → the
    ///   receipt's level, capped by the policy ceiling;
    /// * a verification claim the consumer could not substantiate →
    ///   `Unverified`;
    /// * no verification claim at all → the level the policy grants to
    ///   unverified evidence ([`TrustPolicy::unverified_policy_level`]).
    pub fn effective_trust_at(
        envelope: &EvidenceEnvelope,
        receipt: Option<&crate::verification::VerificationReceipt>,
        now: i64,
    ) -> TrustLevel {
        // The identity state (when an identity is claimed at all).
        if let Some(identity) = envelope.producer_identity.as_ref() {
            // Identity must be established first: unauthenticated producer → Unverified.
            if !identity.authenticated {
                return TrustLevel::Unverified;
            }
            // Key must not be revoked.
            if identity.revoked {
                return TrustLevel::Unverified;
            }
            // Key must not be expired (full RFC 3339 vs the injected clock, fail-closed).
            if let Some(expires_at) = &identity.expires_at {
                if is_expired_rfc3339(expires_at, now) {
                    return TrustLevel::Unverified;
                }
            }
        }
        // The policy ceiling: the highest level this evidence could ever reach.
        let ceiling = Self::evaluate(
            envelope.producer_kind,
            envelope.evidence_type,
            envelope.verification_status,
        );
        // A receipt is the only thing that can raise the level above SelfReported.
        if let Some(receipt) = receipt {
            // The receipt must be bound to this evidence, this execution and this key.
            let bound = receipt.evidence_id() == envelope.evidence_id.as_str()
                && receipt.execution_id() == envelope.execution_id.as_str()
                && envelope.producer_identity.as_ref().is_some_and(|identity| {
                    receipt.key_id() == identity.key_id
                        && receipt.key_version() == identity.key_version
                });
            if !bound {
                return TrustLevel::Unverified;
            }
            return std::cmp::min(receipt.trust_level(), ceiling);
        }
        // Without a receipt the producer metadata is declarative only.
        if envelope.consumer_verified || envelope.effective_trust_level.is_some() {
            // An unsubstantiated verification claim: nothing was verified.
            return TrustLevel::Unverified;
        }
        if envelope.producer_identity.is_some() {
            // An identity was claimed but never verified by the consumer.
            return TrustLevel::SelfReported;
        }
        // No verification claim at all: trusted by policy only.
        Self::unverified_policy_level(envelope)
    }

    /// Effective trust level decided by the consumer using the system clock.
    ///
    /// The wall clock is read **only** inside
    /// [`crate::clock::SystemTrustClock`]. Prefer
    /// [`TrustPolicy::effective_trust_at`] with an injected clock in tests so
    /// expiry decisions are deterministic.
    pub fn effective_trust(
        envelope: &EvidenceEnvelope,
        receipt: Option<&crate::verification::VerificationReceipt>,
    ) -> TrustLevel {
        let now = crate::clock::SystemTrustClock.now_unix();
        Self::effective_trust_at(envelope, receipt, now)
    }
}

/// Producer identity as claimed by the producer and verified (or not) by the consumer.
///
/// The `authenticated`, `signature_valid` and `key_version` fields are set by the consumer
/// after independent verification — they are **not** taken from the producer's self-declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProducerIdentity {
    /// Key identifier used to sign the evidence.
    pub key_id: String,
    /// Key version, for rotation.
    pub key_version: u64,
    /// Signature over the evidence payload, base64-encoded (consumer-verified).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// Signature algorithm (e.g. `Ed25519`, `ES256`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_algorithm: Option<String>,
    /// Key expiration (RFC 3339). `None` means no expiry recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// Whether the key has been revoked.
    #[serde(default)]
    pub revoked: bool,
    /// Whether the consumer has independently authenticated this producer identity.
    #[serde(default)]
    pub authenticated: bool,
    /// Whether the consumer verified the signature over the payload.
    /// This is **not** taken from the producer's self-declaration; it is set by the
    /// consumer after independent verification. Must be accompanied by
    /// `signature_verified_by` (verifier provenance) to be trustworthy — a
    /// producer-self-asserted `signature_valid` alone does not authenticate the producer.
    #[serde(default)]
    pub signature_valid: bool,
    /// Verifier that performed the consumer-side signature verification (provenance).
    /// Without this, `signature_valid` is treated as an untrusted self-assertion and
    /// cannot elevate trust above `SelfReported`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_verified_by: Option<String>,
    /// Cryptographic verification method used (e.g. `Ed25519`, `ES256`).
    /// Records the actual algorithm used for consumer-side signature verification,
    /// so the trust chain is auditable end-to-end. Absence means no independent
    /// cryptographic verification was performed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_verification_method: Option<String>,
}

impl ProducerIdentity {
    /// Construct an unauthenticated producer identity (consumer has not verified it yet).
    pub fn unauthenticated(key_id: impl Into<String>, key_version: u64) -> Self {
        Self {
            key_id: key_id.into(),
            key_version,
            signature: None,
            signature_algorithm: None,
            expires_at: None,
            revoked: false,
            authenticated: false,
            signature_valid: false,
            signature_verified_by: None,
            signature_verification_method: None,
        }
    }
}
/// Whether an RFC 3339 expiry timestamp is at or before `now` (unix seconds),
/// fail-closed: an unparseable or invalid timestamp is treated as expired.
///
/// Accepts `YYYY-MM-DDTHH:MM:SSZ` and `YYYY-MM-DDTHH:MM:SS±HH:MM` (fractional
/// seconds optional). Any deviation from RFC 3339 fails closed (expired = true)
/// so a malformed producer timestamp can never be used to extend trust.
pub(crate) fn is_expired_rfc3339(expires_at: &str, now: i64) -> bool {
    match parse_rfc3339(expires_at) {
        Some(expires) => expires <= now,
        None => true, // invalid timestamp → fail-closed (expired)
    }
}

/// Parse an RFC 3339 timestamp into unix seconds.
///
/// Handles `YYYY-MM-DDTHH:MM:SSZ`, `YYYY-MM-DDTHH:MM:SS±HH:MM`, and an
/// optional fractional-seconds fragment. Returns `None` for any malformed input.
pub(crate) fn parse_rfc3339(s: &str) -> Option<i64> {
    let s = s.trim();
    // Minimum valid length: "YYYY-MM-DDTHH:MM:SSZ" = 20 chars.
    if s.len() < 20 {
        return None;
    }
    let (body, offset_str) = if let Some(rest) = s.strip_suffix('Z') {
        (rest, "+00:00")
    } else if s.ends_with('+') || s.ends_with('-') {
        // Find the time-offset sign (after the 'T').
        let sign_idx = s[11..].rfind(|c| ['+', '-'].contains(&c))? + 11;
        (&s[..sign_idx], &s[sign_idx..])
    } else {
        return None;
    };

    // Strip optional fractional seconds: "YYYY-MM-DDTHH:MM:SS.ffffff" → "YYYY-MM-DDTHH:MM:SS".
    let (date_part, time_part) = body.split_once('T')?;
    let (time_part, _) = time_part.split_once('.').unwrap_or((time_part, ""));
    let time_part = time_part.trim_end_matches(|c| ['Z', '+', '-'].contains(&c));

    let (date_str, time_str) = (date_part, time_part);

    // Parse date YYYY-MM-DD.
    let mut ds = date_str.split('-');
    let year: i64 = ds.next()?.parse().ok()?;
    let month: i64 = ds.next()?.parse().ok()?;
    let day: i64 = ds.next()?.parse().ok()?;

    // Parse time HH:MM:SS.
    let mut ts = time_str.split(':');
    let hour: i64 = ts.next()?.parse().ok()?;
    let minute: i64 = ts.next()?.parse().ok()?;
    let second: i64 = ts.next()?.parse().ok()?;

    // Basic range validation.
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }

    // Parse offset ±HH:MM.
    let (sign, rest) = offset_str.split_at(1);
    let mut os = rest.split(':');
    let off_hour: i64 = os.next()?.parse().ok()?;
    let off_min: i64 = os.next()?.parse().ok()?;
    if off_hour > 23 || off_min > 59 {
        return None;
    }
    let offset_secs = off_hour * 3600 + off_min * 60;
    let offset_secs = if sign == "-" {
        -offset_secs
    } else {
        offset_secs
    };

    // Days from civil (Howard Hinnant's algorithm) → days since 1970-01-01.
    let shifted_month = year + month - 3;
    // era handles years before/after 0 for the 400-year cycle.
    let era = if shifted_month >= 0 {
        shifted_month / 400
    } else {
        (shifted_month - 399) / 400
    };
    let yoe = shifted_month - era * 400; // [0, 400]
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    let days_from_civil = era * 146097 + doe - 719468;

    let secs = days_from_civil * 86400 + hour * 3600 + minute * 60 + second - offset_secs;
    Some(secs)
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

    /// An envelope carrying the given producer identity.
    ///
    /// The consumer has verified nothing here: the envelope carries the
    /// producer's own (declarative) identity metadata and no consumer receipt.
    fn envelope_with_identity(
        producer_kind: ProducerKind,
        evidence_type: EvidenceType,
        trust_level: TrustLevel,
        identity: ProducerIdentity,
    ) -> EvidenceEnvelope {
        let mut envelope = envelope(
            producer_kind,
            evidence_type,
            trust_level,
            VerificationStatus::Verified,
        );
        envelope.producer_identity = Some(identity);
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

    /// F02: Unauthenticated producer cannot elevate trust above Unverified,
    /// even with Verified verification_status and high self-declared trust_level.
    #[test]
    fn unauthenticated_producer_cannot_elevate_trust() {
        let identity = ProducerIdentity::unauthenticated("key:evil-producer", 1);
        let level = TrustPolicy::effective_trust(
            &envelope_with_identity(
                ProducerKind::ExternalSystem,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
                identity,
            ),
            None,
        );
        assert_eq!(
            level,
            TrustLevel::Unverified,
            "unauthenticated producer must not elevate trust"
        );
    }

    /// F02: Revoked key cannot elevate trust, collapsing to Unverified.
    #[test]
    fn revoked_key_cannot_elevate_trust() {
        let mut identity = ProducerIdentity::unauthenticated("key:revoked", 1);
        identity.authenticated = true;
        identity.signature = Some("sig".to_string());
        identity.signature_valid = true;
        identity.signature_verified_by = Some("consumer-verifier".to_string());
        identity.revoked = true;
        let level = TrustPolicy::effective_trust(
            &envelope_with_identity(
                ProducerKind::ExternalSystem,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
                identity,
            ),
            None,
        );
        assert_eq!(
            level,
            TrustLevel::Unverified,
            "revoked key must collapse trust to Unverified"
        );
    }

    /// F02: Expired key cannot elevate trust, collapsing to Unverified.
    #[test]
    fn expired_key_cannot_elevate_trust() {
        let mut identity = ProducerIdentity::unauthenticated("key:expired", 1);
        identity.authenticated = true;
        identity.signature = Some("sig".to_string());
        identity.signature_valid = true;
        identity.expires_at = Some("2000-01-01T00:00:00Z".to_string());
        let level = TrustPolicy::effective_trust(
            &envelope_with_identity(
                ProducerKind::ExternalSystem,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
                identity,
            ),
            None,
        );
        assert_eq!(
            level,
            TrustLevel::Unverified,
            "expired key must collapse trust to Unverified"
        );
    }

    /// F02: Missing signature caps trust at SelfReported even for authenticated producers.
    #[test]
    fn missing_signature_caps_at_self_reported() {
        let mut identity = ProducerIdentity::unauthenticated("key:nosig", 1);
        identity.authenticated = true;
        // No signature set
        let level = TrustPolicy::effective_trust(
            &envelope_with_identity(
                ProducerKind::Tool,
                EvidenceType::ToolResult,
                TrustLevel::SelfReported,
                identity,
            ),
            None,
        );
        assert_eq!(
            level,
            TrustLevel::SelfReported,
            "missing signature caps tool_result at SelfReported"
        );
    }

    /// F02: Effective trust ignores the envelope's self-declared trust_level — the envelope
    /// field is not an input to effective_trust at all. A producer claiming HumanAuthorized
    /// in the envelope gets only what its verified identity warrants.
    #[test]
    fn effective_trust_ignores_envelope_self_declared_level() {
        let mut identity = ProducerIdentity::unauthenticated("key:agent", 1);
        identity.authenticated = true;
        identity.signature = Some("sig".to_string());
        identity.signature_valid = true;
        identity.expires_at = Some("2099-12-31T23:59:59Z".to_string());
        // Even though the envelope self-declares HumanAuthorized, effective trust is
        // computed from the verified identity — an Agent can only reach SelfReported.
        let level = TrustPolicy::effective_trust(
            &envelope_with_identity(
                ProducerKind::Agent,
                EvidenceType::AgentSelfReport,
                TrustLevel::HumanAuthorized,
                identity,
            ),
            None,
        );
        assert_eq!(
            level,
            TrustLevel::SelfReported,
            "agent self-report cannot exceed SelfReported regardless of envelope declaration"
        );
    }

    /// F02: Same Producer Identity with different key versions are distinct identities.
    #[test]
    fn different_key_version_is_distinct_identity() {
        let v1 = ProducerIdentity::unauthenticated("key:rotated", 1);
        let v2 = ProducerIdentity::unauthenticated("key:rotated", 2);
        assert_ne!(v1.key_version, v2.key_version);
        // Both unauthenticated → both Unverified
        assert_eq!(
            TrustPolicy::effective_trust(
                &envelope_with_identity(
                    ProducerKind::ExternalSystem,
                    EvidenceType::ExternalConfirmation,
                    TrustLevel::ExternallyConfirmed,
                    v1,
                ),
                None,
            ),
            TrustLevel::Unverified
        );
        assert_eq!(
            TrustPolicy::effective_trust(
                &envelope_with_identity(
                    ProducerKind::ExternalSystem,
                    EvidenceType::ExternalConfirmation,
                    TrustLevel::ExternallyConfirmed,
                    v2,
                ),
                None,
            ),
            TrustLevel::Unverified
        );
    }

    /// REV-019: a fully "authenticated" identity is **not** enough any more.
    ///
    /// The producer's own metadata is declarative only: without a consumer
    /// receipt the level stays at §SelfReported§, whatever the producer
    /// asserted about its own signature.
    #[test]
    fn fully_verified_identity_without_receipt_cannot_reach_policy_value() {
        let mut identity = ProducerIdentity::unauthenticated("key:good", 1);
        identity.authenticated = true;
        identity.signature = Some("sig".to_string());
        identity.signature_valid = true;
        identity.signature_verified_by = Some("consumer-verifier".to_string());
        identity.signature_verification_method = Some("Ed25519".to_string());
        identity.expires_at = Some("2099-12-31T23:59:59Z".to_string());
        let level = TrustPolicy::effective_trust(
            &envelope_with_identity(
                ProducerKind::ExternalSystem,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
                identity,
            ),
            None,
        );
        assert_eq!(
            level,
            TrustLevel::SelfReported,
            "producer metadata alone must not reach the policy value"
        );
    }

    /// P1-02: 生产者自称 ProducerKind::Runtime 并带 producer identity，但无
    /// Consumer Verification Receipt，不得获得 RuntimeObserved；未经消费者
    /// 认证的 identity 会导致信任坍塌到 Unverified。
    #[test]
    fn runtime_producer_without_receipt_cannot_reach_runtime_observed() {
        let identity = ProducerIdentity::unauthenticated("key:claimed-runtime", 1);
        let level = TrustPolicy::effective_trust(
            &envelope_with_identity(
                ProducerKind::Runtime,
                EvidenceType::RuntimeObservation,
                TrustLevel::RuntimeObserved,
                identity,
            ),
            None,
        );
        assert_eq!(
            level,
            TrustLevel::Unverified,
            "runtime producer identity claim without consumer receipt must not reach RuntimeObserved"
        );
    }

    /// P1-02: 生产者完全不提供 producer identity，仅凭 producer_kind =
    /// Runtime 也不得获得 RuntimeObserved；应坍缩到 Unverified。
    #[test]
    fn runtime_without_identity_cannot_reach_runtime_observed() {
        let envelope = envelope(
            ProducerKind::Runtime,
            EvidenceType::RuntimeObservation,
            TrustLevel::RuntimeObserved,
            VerificationStatus::Verified,
        );
        assert_eq!(
            envelope.producer_identity, None,
            "this case intentionally carries no producer identity at all"
        );
        let level = TrustPolicy::effective_trust(&envelope, None);
        assert_eq!(
            level,
            TrustLevel::Unverified,
            "runtime evidence without any identity must not reach RuntimeObserved"
        );
    }

    /// F04: Invalid signature (signature_valid == false) caps trust at SelfReported
    /// even when a signature string is present.
    #[test]
    fn invalid_signature_caps_at_self_reported() {
        let mut identity = ProducerIdentity::unauthenticated("key:bad-sig", 1);
        identity.authenticated = true;
        identity.signature = Some("sig".to_string());
        identity.signature_valid = false;
        identity.signature_verified_by = Some("consumer-verifier".to_string());
        identity.expires_at = Some("2099-12-31T23:59:59Z".to_string());
        let now = parse_rfc3339("2026-07-01T00:00:00Z").expect("valid now");
        let level = TrustPolicy::effective_trust_at(
            &envelope_with_identity(
                ProducerKind::ExternalSystem,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
                identity,
            ),
            None,
            now,
        );
        assert_eq!(
            level,
            TrustLevel::SelfReported,
            "invalid signature caps at SelfReported"
        );
    }

    /// F04: Producer-self-asserted signature_valid without verifier provenance
    /// cannot elevate trust above SelfReported.
    #[test]
    fn self_asserted_signature_without_provenance_caps_at_self_reported() {
        let mut identity = ProducerIdentity::unauthenticated("key:self-asserted", 1);
        identity.authenticated = true;
        identity.signature = Some("sig".to_string());
        identity.signature_valid = true; // producer/self-asserted, no provenance
                                         // signature_verified_by deliberately left None
        identity.expires_at = Some("2099-12-31T23:59:59Z".to_string());
        let now = parse_rfc3339("2026-07-01T00:00:00Z").expect("valid now");
        let level = TrustPolicy::effective_trust_at(
            &envelope_with_identity(
                ProducerKind::ExternalSystem,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
                identity,
            ),
            None,
            now,
        );
        assert_eq!(
            level,
            TrustLevel::SelfReported,
            "self-asserted signature without provenance caps at SelfReported"
        );
    }

    /// F04: Same-year expiry earlier than `now` is expired (a year-only compare
    /// would wrongly accept it).
    #[test]
    fn same_year_expiry_earlier_than_now_is_expired() {
        let mut identity = ProducerIdentity::unauthenticated("key:same-year-expired", 1);
        identity.authenticated = true;
        identity.signature = Some("sig".to_string());
        identity.signature_valid = true;
        identity.signature_verified_by = Some("consumer-verifier".to_string());
        identity.expires_at = Some("2026-01-01T00:00:00Z".to_string());
        let now = parse_rfc3339("2026-07-01T00:00:00Z").expect("valid now");
        let level = TrustPolicy::effective_trust_at(
            &envelope_with_identity(
                ProducerKind::ExternalSystem,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
                identity,
            ),
            None,
            now,
        );
        assert_eq!(
            level,
            TrustLevel::Unverified,
            "same-year earlier expiry is expired"
        );
    }

    /// F04: Malformed timestamp fails closed (treated as expired).
    #[test]
    fn malformed_timestamp_is_fail_closed_expired() {
        let mut identity = ProducerIdentity::unauthenticated("key:malformed", 1);
        identity.authenticated = true;
        identity.signature = Some("sig".to_string());
        identity.signature_valid = true;
        identity.signature_verified_by = Some("consumer-verifier".to_string());
        identity.expires_at = Some("not-a-timestamp".to_string());
        let now = parse_rfc3339("2026-07-01T00:00:00Z").expect("valid now");
        let level = TrustPolicy::effective_trust_at(
            &envelope_with_identity(
                ProducerKind::ExternalSystem,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
                identity,
            ),
            None,
            now,
        );
        assert_eq!(
            level,
            TrustLevel::Unverified,
            "malformed timestamp fails closed"
        );
    }

    /// F04: Missing signature_valid caps at SelfReported.
    #[test]
    fn missing_signature_valid_caps_at_self_reported() {
        let mut identity = ProducerIdentity::unauthenticated("key:nosigvalid", 1);
        identity.authenticated = true;
        identity.signature = Some("sig".to_string());
        identity.signature_valid = false;
        identity.expires_at = Some("2099-12-31T23:59:59Z".to_string());
        let now = parse_rfc3339("2026-07-01T00:00:00Z").expect("valid now");
        let level = TrustPolicy::effective_trust_at(
            &envelope_with_identity(
                ProducerKind::ExternalSystem,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
                identity,
            ),
            None,
            now,
        );
        assert_eq!(
            level,
            TrustLevel::SelfReported,
            "signature_valid=false caps at SelfReported"
        );
    }
}

//! Shared test helper: sign fixture evidence with a test key and verify it.
//!
//! The trust model never accepts producer-asserted `consumer_verified` /
//! `effective_trust_level` markers as proof. Positive tests therefore sign the
//! envelopes with a test key and hand the verifier to the engine (or pass the
//! resulting receipts to the provenance chain), so the trust they assert is
//! actually established by the consumer-side verifier.

use std::sync::Arc;

use abe_evidence::{
    ed25519_dalek::{SigningKey, VerifyingKey},
    sign_envelope, EvidenceEnvelope, EvidenceVerifier, TrustRing, VerificationReceipt, Verifier,
};

pub const KEY_ID: &str = "key:abe-test";
pub const KEY_VERSION: u64 = 1;
pub const NOW: i64 = 1_765_000_000;

pub fn ring() -> TrustRing {
    let signing = SigningKey::from_bytes(&[42u8; 32]);
    let verifying = VerifyingKey::from(&signing);
    let public_key_hex: String = verifying
        .to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let value = serde_json::json!({
        "keys": [{
            "key_id": KEY_ID,
            "key_version": KEY_VERSION,
            "algorithm": "Ed25519",
            "public_key_hex": public_key_hex,
            "expires_at": Option::<String>::None,
            "revoked": false,
        }]
    });
    TrustRing::parse(&value.to_string()).expect("test trust ring parses")
}

pub fn verifier() -> Verifier {
    Verifier::new(ring())
}

pub fn verifier_arc() -> Arc<dyn EvidenceVerifier> {
    Arc::new(verifier())
}

/// Sign every envelope in place with the test key and verify it, returning the
/// consumer receipts in the same order as `evidence`.
pub fn sign_and_verify(evidence: &mut [EvidenceEnvelope]) -> Vec<VerificationReceipt> {
    let signing = SigningKey::from_bytes(&[42u8; 32]);
    let verifier = verifier();
    let mut receipts = Vec::new();
    for envelope in evidence {
        sign_envelope(envelope, KEY_ID, KEY_VERSION, &signing).expect("fixture evidence signs");
        let verified = verifier
            .verify_at(envelope, None, NOW)
            .expect("fixture evidence verifies");
        // Replace with the consumer-verified envelope so consumer-derived trust
        // does not depend on the producer-declared `authenticated` flag.
        *envelope = verified.envelope;
        receipts.push(verified.receipt);
    }
    receipts
}

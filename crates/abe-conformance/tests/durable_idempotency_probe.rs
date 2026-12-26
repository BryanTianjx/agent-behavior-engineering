//! Regression probe for the idempotency key of a retry (Issue #114 / ABE-REV-019).
//!
//! The probe deliberately uses only the stable part of the Durable Execution API so
//! that it compiles against the pre-fix code as well: before the fix the retry
//! dropped the idempotency key and this test failed; after the fix it passes.

use abe_conformance::durable_execution::DurableEngine;
use abe_core::StableId;

#[test]
fn retry_keeps_the_same_idempotency_key() {
    let mut engine = DurableEngine::new();
    let instance = StableId::new("inst:probe").expect("valid");
    let contract = StableId::new("contract:probe").expect("valid");
    let state = StableId::new("CREATED").expect("valid");
    engine.create_instance(instance.clone(), contract, state);

    let first = engine
        .start_attempt(
            &instance,
            StableId::new("attempt:1").expect("valid"),
            Some("key-probe"),
        )
        .expect("first attempt starts");
    assert_eq!(first.idempotency_key.as_deref(), Some("key-probe"));

    engine
        .fail_attempt(&instance, "transient error".to_string())
        .expect("attempt failed");

    let retry = engine
        .retry_attempt(&instance, StableId::new("attempt:2").expect("valid"))
        .expect("the retry is allowed after a failure without side effect");
    assert_eq!(
        retry.idempotency_key.as_deref(),
        Some("key-probe"),
        "a retry must reuse the idempotency key of the original attempt"
    );

    // The key stays registered, so a second dispatch with it is refused.
    let duplicate = engine.start_attempt(
        &instance,
        StableId::new("attempt:3").expect("valid"),
        Some("key-probe"),
    );
    assert!(
        duplicate.is_none(),
        "the consumed idempotency key must block a second dispatch"
    );

    let consumed = engine.instance(&instance).expect("instance");
    assert!(
        consumed
            .consumed_idempotency_keys
            .iter()
            .any(|key| key.as_str() == "key-probe"),
        "the idempotency key must stay registered after the retry"
    );
}

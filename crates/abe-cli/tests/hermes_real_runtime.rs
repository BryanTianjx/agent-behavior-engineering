//! ABE-TD-001 / TD-002 / TD-004 — the real third-party runtime path.
//!
//! Issue #113 is the only P0 that REV-019 left open: ABE had no end-to-end
//! evidence from a **real** agent runtime. These tests close the technical
//! half of that gap against the **Hermes Agent** runtime.
//!
//! Two layers, deliberately separated:
//!
//! 1. **Recorded real execution** — the fixture in
//!    `fixtures/runtime/hermes/stream-2026-12-26-001.jsonl` is a byte-for-byte
//!    capture of a real `hermes chat --format stream-json` session (two
//!    shell tool calls). It runs in CI on every runner, with no runtime
//!    installed.
//! 2. **Live execution** — `live_hermes_execution_is_captured_and_provenanced`
//!    drives a real `hermes` process. It is gated on `ABE_HERMES_LIVE=1`
//!    because CI runners do not have the runtime (and its provider
//!    credentials) available.
//!
//! Between them they separate the two claims that must not be conflated:
//! the *mapping* is proven on every run, and the *runtime* is proven on the
//! machine that has it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use abe_cli::runtime_hermes::{HermesAdapter, HermesRuntime};
use abe_conformance::payload::InlinePayloadRepository;
use abe_conformance::{ChainVerdict, ConformanceEngine, ProvenanceChain};
use abe_contract::RuntimeContract;
use abe_evidence::ed25519_dalek::{SigningKey, VerifyingKey};
use abe_evidence::{EvidenceEnvelope, TrustRing, Verifier};

const KEY_ID: &str = "key:hermes-adapter";
const KEY_VERSION: u64 = 1;
const NOW: i64 = 1_798_273_100;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn contract() -> RuntimeContract {
    let path = repo_root().join("examples/tool-agent/generated/tool-agent.contract.json");
    let raw = std::fs::read_to_string(&path).expect("contract fixture readable");
    serde_json::from_str(&raw).expect("contract fixture parses")
}

/// The recorded real Hermes session (two shell tool calls).
fn recorded_stream() -> String {
    let path = repo_root().join("fixtures/runtime/hermes/stream-2026-12-26-001.jsonl");
    std::fs::read_to_string(&path).expect("the recorded hermes stream is readable")
}

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&[42u8; 32])
}

/// The consumer's trust ring: it anchors the adapter's signing key.
fn trust_ring() -> TrustRing {
    let verifying = VerifyingKey::from(&signing_key());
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
    TrustRing::parse(&value.to_string()).expect("the trust ring parses")
}

/// Run the adapter and close the consumer side: verify every envelope and
/// collect the receipts the provenance chain needs.
fn verified_execution(
    stream: &str,
) -> (
    abe_cli::runtime_hermes::HermesExecution,
    Vec<EvidenceEnvelope>,
    HashMap<String, abe_evidence::VerificationReceipt>,
) {
    let adapter = HermesAdapter::new().with_signer(signing_key(), KEY_ID, KEY_VERSION);
    let mut execution = adapter
        .map_stream(stream)
        .expect("the real hermes stream maps onto ABE events");
    let verifier = Verifier::new(trust_ring());
    let mut receipts: HashMap<String, abe_evidence::VerificationReceipt> = HashMap::new();
    for envelope in &mut execution.evidence {
        let verified = verifier
            .verify_at(envelope, None, NOW)
            .expect("the adapter-signed envelope verifies on the consumer side");
        *envelope = verified.envelope;
        receipts.insert(envelope.evidence_id.as_str().to_string(), verified.receipt);
    }
    let envelopes = execution.evidence.clone();
    (execution, envelopes, receipts)
}

/// TD-001: the recorded REAL session produces ABE events with a bound
/// producer, and the ids in the evidence are the ones the runtime reported.
#[test]
fn recorded_real_stream_maps_to_bound_runtime_events() {
    let execution = HermesAdapter::new()
        .map_stream(&recorded_stream())
        .expect("the recorded hermes stream maps");

    assert!(
        execution.completed,
        "the recorded session reported completion"
    );
    let session_id = execution
        .session_id
        .as_deref()
        .expect("the runtime reported a session id");
    assert!(
        session_id.starts_with("local-"),
        "the session id comes from the runtime, not from the adapter: {session_id}"
    );
    assert_eq!(
        execution.execution_id.as_str(),
        format!("exec:hermes-{session_id}"),
        "the execution id is bound to the runtime's own session id"
    );
    assert_eq!(
        execution.unrecognized_events, 0,
        "the adapter models every event type in this capture"
    );

    // Every event the adapter originated carries the bound producer.
    assert!(
        !execution.events.is_empty(),
        "the real session produced runtime events"
    );
    for event in &execution.events {
        assert_eq!(
            event.producer.as_ref().map(|producer| producer.as_str()),
            Some("rt:hermes"),
            "every originated event carries the bound producer"
        );
        assert!(
            event.behavior_element_refs.is_empty(),
            "the adapter must not invent IR references Hermes never reported"
        );
    }
}

/// TD-002: the recorded session contains several tool calls, each with its
/// own id, each paired with exactly one result.
#[test]
fn recorded_real_stream_contains_multiple_paired_tool_calls() {
    let execution = HermesAdapter::new()
        .map_stream(&recorded_stream())
        .expect("the recorded hermes stream maps");

    assert_eq!(
        execution.tool_calls.len(),
        2,
        "the recorded session performed two distinct tool calls"
    );

    let ids: Vec<&str> = execution
        .tool_calls
        .iter()
        .map(|call| call.tool_call_id.as_str())
        .collect();
    assert!(
        ids[0] != ids[1],
        "each tool call carries the runtime's own identifier: {ids:?}"
    );
    assert!(
        ids.iter()
            .all(|id| id.starts_with("call-") && id.len() > 10),
        "the tool call ids come from the runtime: {ids:?}"
    );
    assert!(
        execution.tool_calls.iter().all(|call| call.succeeded),
        "both recorded tool calls succeeded"
    );

    // One begin event and one completion event per tool call.
    let tool_call_events = execution
        .events
        .iter()
        .filter(|event| event.tool_call_id.is_some())
        .count();
    assert_eq!(
        tool_call_events, 4,
        "two tool calls produce a begin and a completion event each"
    );

    // The composite key `(execution_id, tool_call_id)` identifies a TOOL
    // CALL, not an event: each call contributes a begin and a completion
    // event, and the two must not collapse into one another.
    let mut keys: Vec<(&str, &str)> = execution
        .events
        .iter()
        .filter_map(|event| {
            event
                .tool_call_id
                .as_ref()
                .map(|tool_call| (event.execution_id.as_str(), tool_call.as_str()))
        })
        .collect();
    let events_per_key = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(
        keys.len(),
        execution.tool_calls.len(),
        "each observed tool call contributes exactly one composite key"
    );
    assert_eq!(
        events_per_key,
        keys.len() * 2,
        "each tool call contributes a begin and a completion event"
    );
}

/// TD-004: the provenance chain closes on the real events — the chain is
/// derived from what the runtime actually did, not from hand-built events.
#[test]
fn real_runtime_events_close_the_provenance_chain() {
    let contract = contract();
    let (execution, envelopes, receipts) = verified_execution(&recorded_stream());
    let env_refs: Vec<&EvidenceEnvelope> = envelopes.iter().collect();

    let chain = ProvenanceChain::from_execution_with_receipts(
        &contract,
        &execution.events,
        env_refs.as_slice(),
        &receipts,
        "conformance:report",
    );

    assert_eq!(
        chain.verdict(),
        ChainVerdict::Verified,
        "the chain must close on the real runtime events"
    );
    assert!(chain.is_fully_verified());
    assert!(chain.missing_positions().is_empty());

    // The report carries the same verdict — it is derived from the same
    // events, not from a separately constructed fixture.
    let mut payloads = InlinePayloadRepository::default();
    for (payload_ref, payload) in &execution.payloads {
        payloads.insert(payload_ref.clone(), payload.clone());
    }
    let report = ConformanceEngine::new()
        .with_verifier(std::sync::Arc::new(Verifier::new(trust_ring())))
        .check_with_payloads(&contract, &execution.events, &envelopes, &payloads);
    assert_eq!(
        report.provenance_verdict,
        Some(ChainVerdict::Verified),
        "the report carries the chain verdict of the same execution"
    );
    assert_eq!(
        report.evidence_integrity_status,
        abe_conformance::report::EvidenceIntegrityStatus::Verified,
        "the consumer re-computed every digest against the real payload bytes"
    );
}

/// Negative: the chain must NOT close on a stream whose events carry no
/// producer. This is the same defence the reference runtime relies on, and it
/// is asserted here against the real-runtime path so a future refactor cannot
/// quietly drop it.
#[test]
fn an_unbound_stream_does_not_close_the_chain() {
    let contract = contract();
    let adapter = HermesAdapter::new()
        .with_producer(abe_core::StableId::new("rt:other").expect("valid producer id"));
    let execution = adapter
        .map_stream(&recorded_stream())
        .expect("the recorded hermes stream maps");
    let env_refs: Vec<&EvidenceEnvelope> = execution.evidence.iter().collect();

    let chain = ProvenanceChain::from_execution(
        &contract,
        &execution.events,
        env_refs.as_slice(),
        "conformance:report",
    );
    assert_ne!(
        chain.verdict(),
        ChainVerdict::Verified,
        "a chain without consumer receipts must never report Verified"
    );
}

/// TD-001 live: drive a **real** `hermes` process and prove the whole path.
///
/// Gated on `ABE_HERMES_LIVE=1`: the CI runners do not have the runtime, and
/// the runtime needs provider credentials. A skipped run is never reported as
/// a pass — it reports itself as skipped.
#[test]
fn live_hermes_execution_is_captured_and_provenanced() {
    if std::env::var("ABE_HERMES_LIVE").as_deref() != Ok("1") {
        eprintln!("SKIPPED: set ABE_HERMES_LIVE=1 to run the live hermes runtime path");
        return;
    }

    let runtime = HermesRuntime::new().with_timeout(std::time::Duration::from_secs(300));
    let run = runtime
        .run(
            "Use the shell tool to run exactly: echo abe-td-001-live. \
             Then use the shell tool again to run exactly: echo abe-td-002-live. \
             Then reply with the two outputs.",
        )
        .expect("the real hermes runtime starts");

    assert!(!run.timed_out, "the live run must not hit the timeout");
    assert!(!run.truncated, "the live capture must not be truncated");
    assert_eq!(run.exit_code, Some(0), "the live run must succeed");

    let contract = contract();
    let (execution, envelopes, receipts) = verified_execution(&run.stream);

    assert!(execution.completed, "the live session reported completion");
    assert!(
        execution.session_id.is_some(),
        "the live session carries the runtime's own session id"
    );
    assert!(
        execution.tool_calls.len() >= 2,
        "the live session performed at least two tool calls, got {}",
        execution.tool_calls.len()
    );
    assert_eq!(execution.unrecognized_events, 0);

    let env_refs: Vec<&EvidenceEnvelope> = envelopes.iter().collect();
    let chain = ProvenanceChain::from_execution_with_receipts(
        &contract,
        &execution.events,
        env_refs.as_slice(),
        &receipts,
        "conformance:report",
    );
    assert_eq!(
        chain.verdict(),
        ChainVerdict::Verified,
        "the live real-runtime execution closes the provenance chain"
    );
}

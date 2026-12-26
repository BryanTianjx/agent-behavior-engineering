//! ABE-008 / AUD3-F14 — producer source binding on the runtime write paths.
//!
//! `RuntimeEvent.producer` was introduced with AUD3-F14, and the provenance
//! chain refuses to reach `Verified` without a producer bound on the
//! `tool_call` (3) and `runtime_event` (4) nodes. Before this file, the two
//! components that actually emit runtime events — the Reference Runtime and
//! the Runtime Adapter's ToolCall Collector — hard-coded `producer: None` on
//! every event they wrote, so the chain could only be closed by
//! hand-constructed events that no production path produces.
//!
//! These tests exercise the production path: a collector originates the
//! events, and the chain is derived from what the collector actually collected.

use abe_conformance::collector::ToolCallCollector;
use abe_conformance::{
    ChainVerdict, ConformanceEngine, ProvenanceChain, ReferenceRuntime, RuntimeEvent,
    RuntimeEventKind,
};
use abe_contract::RuntimeContract;
use abe_core::StableId;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[path = "../src/test_support.rs"]
mod trust;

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

fn envelopes() -> Vec<abe_evidence::EvidenceEnvelope> {
    let path = repo_root().join("examples/tool-agent/generated/runtime/evidence.json");
    let raw = std::fs::read_to_string(&path).expect("evidence fixture readable");
    serde_json::from_str(&raw).expect("evidence fixture parses")
}

fn id(value: &str) -> StableId {
    StableId::new(value).expect("valid stable id")
}

fn producer_of(event: &RuntimeEvent) -> Option<String> {
    event.producer.as_ref().map(|producer| producer.to_string())
}

/// ABE-008: the collector originates the events, so it stamps its bound
/// producer on them — and the chain closes on those events, without a single
/// hand-built `RuntimeEvent` in the test.
#[test]
fn producer_bound_collector_closes_the_provenance_chain_from_real_collection() {
    let contract = contract();
    let mut envelopes = envelopes();
    let receipts = trust::sign_and_verify(&mut envelopes);
    let receipt_map: HashMap<String, abe_evidence::VerificationReceipt> = envelopes
        .iter()
        .zip(&receipts)
        .map(|(envelope, receipt)| (envelope.evidence_id.as_str().to_string(), receipt.clone()))
        .collect();
    let env_refs: Vec<&abe_evidence::EvidenceEnvelope> = envelopes.iter().collect();
    let execution_id = id("exec:local");
    let tool_call_id = id("tc-1");

    let mut collector = ToolCallCollector::new().with_producer(id("rt:adapter"));
    collector.begin_tool_call(
        execution_id.clone(),
        tool_call_id.clone(),
        Some(id("dispatch_read_tool")),
        "2026-11-28T10:00:00Z",
        "2026-11-28T10:00:00Z",
    );
    collector.complete_tool_call(
        execution_id.clone(),
        tool_call_id.clone(),
        "2026-11-28T10:00:01Z",
        "2026-11-28T10:00:01Z",
    );

    let events: Vec<RuntimeEvent> = collector
        .collected()
        .iter()
        .map(|collected| collected.event.clone())
        .collect();
    assert_eq!(events.len(), 2, "the collector wrote both lifecycle events");
    for event in &events {
        assert_eq!(
            producer_of(event).as_deref(),
            Some("rt:adapter"),
            "every originated event must carry the bound producer"
        );
    }

    let chain = ProvenanceChain::from_execution_with_receipts(
        &contract,
        &events,
        env_refs.as_slice(),
        &receipt_map,
        "conformance:report",
    );
    assert_eq!(
        chain.verdict(),
        ChainVerdict::Verified,
        "a bound producer on collected events must close the chain"
    );
    assert!(chain.is_fully_verified());
    assert!(chain.missing_positions().is_empty());

    // The report carries the same verdict — it is derived from the same
    // events the collector wrote, not from a separately constructed fixture.
    let report = ConformanceEngine::new()
        .with_verifier(trust::verifier_arc())
        .check(&contract, &events, &envelopes);
    assert_eq!(report.provenance_verdict, Some(ChainVerdict::Verified));
}

/// Negative: without a binding the events stay unattributed, and an
/// unattributed event must never close the provenance chain.
#[test]
fn collector_without_producer_leaves_the_chain_unbound() {
    let contract = contract();
    let envelopes = envelopes();
    let env_refs: Vec<&abe_evidence::EvidenceEnvelope> = envelopes.iter().collect();

    let mut collector = ToolCallCollector::new();
    collector.begin_tool_call(
        id("exec:local"),
        id("tc-1"),
        Some(id("dispatch_read_tool")),
        "2026-11-28T10:00:00Z",
        "2026-11-28T10:00:00Z",
    );

    let events: Vec<RuntimeEvent> = collector
        .collected()
        .iter()
        .map(|collected| collected.event.clone())
        .collect();
    assert!(
        events.iter().all(|event| event.producer.is_none()),
        "an unbound collector must not assert a producer"
    );

    let chain = ProvenanceChain::from_execution(
        &contract,
        &events,
        env_refs.as_slice(),
        "conformance:report",
    );
    assert_ne!(
        chain.verdict(),
        ChainVerdict::Verified,
        "an unbound producer must never yield a verified chain"
    );
    assert_eq!(chain.verdict(), ChainVerdict::PartiallyVerified);
}

/// Negative: the collector is the origin of the events it *originates*. It
/// must not re-stamp events that arrive from another source — that would
/// vouch for an origin it cannot attest.
#[test]
fn drained_events_keep_their_own_producer() {
    let mut collector = ToolCallCollector::new().with_producer(id("rt:adapter"));

    let foreign = RuntimeEvent {
        event_id: id("evt:foreign"),
        seq: 1,
        kind: RuntimeEventKind::ToolCall,
        execution_id: id("exec:local"),
        attempt_id: None,
        tool_call_id: Some(id("tc-foreign")),
        event_time: "2026-11-28T10:00:00Z".to_string(),
        observed_at: "2026-11-28T10:00:00Z".to_string(),
        persisted_at: None,
        clock_source: Some("system".to_string()),
        behavior_element_refs: Vec::new(),
        source_state: None,
        target_state: None,
        action_id: None,
        producer: Some(id("rt:other")),
    };
    let anonymous = RuntimeEvent {
        event_id: id("evt:anonymous"),
        seq: 2,
        kind: RuntimeEventKind::ToolCall,
        execution_id: id("exec:local"),
        attempt_id: None,
        tool_call_id: Some(id("tc-anonymous")),
        event_time: "2026-11-28T10:00:01Z".to_string(),
        observed_at: "2026-11-28T10:00:01Z".to_string(),
        persisted_at: None,
        clock_source: Some("system".to_string()),
        behavior_element_refs: Vec::new(),
        source_state: None,
        target_state: None,
        action_id: None,
        producer: None,
    };

    let mut source: Vec<RuntimeEvent> = vec![foreign, anonymous];
    let batch = collector.collect_from_source(&mut source);
    assert_eq!(batch.accepted, 2);

    let collected = collector.collected();
    assert_eq!(
        producer_of(&collected[0].event).as_deref(),
        Some("rt:other"),
        "a drained event must keep the producer it arrived with"
    );
    assert_eq!(
        producer_of(&collected[1].event).as_deref(),
        None,
        "the collector must not vouch for an event that arrives unattributed"
    );
}

/// The Reference Runtime is the origin of the events it emits, so it binds
/// its own identity on them.
#[test]
fn reference_runtime_stamps_its_producer_on_emitted_events() {
    let mut runtime = ReferenceRuntime::new(contract(), id("exec:producer"))
        .expect("contract declares an initial state")
        .with_producer(id("rt:reference-runtime"));
    runtime.transition(&id("READY"));

    let events = runtime.events();
    assert!(!events.is_empty(), "the transition must emit an event");
    for event in events {
        assert_eq!(
            producer_of(event).as_deref(),
            Some("rt:reference-runtime"),
            "every event the runtime emits must carry its producer"
        );
    }
}

/// Negative: an unbound runtime stays unattributed — it does not fall back
/// to any assumed identity.
#[test]
fn reference_runtime_without_producer_leaves_events_unattributed() {
    let mut runtime = ReferenceRuntime::new(contract(), id("exec:unbound"))
        .expect("contract declares an initial state");
    runtime.transition(&id("READY"));

    assert!(
        runtime
            .events()
            .iter()
            .all(|event| event.producer.is_none()),
        "an unbound runtime must not assert a producer"
    );
}

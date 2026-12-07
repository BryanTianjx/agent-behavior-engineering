//! Runtime dynamic visualization (ABE-VIS-001 §9 Phase 3) acceptance tests.
//!
//! Covers:
//! 1. Rebuilding the execution timeline from real reference Runtime events (order + durations computable);
//! 2. Event occurrence time and collection time are recorded independently; the collection clock does not participate in ordering;
//! 3. The out-of-order / missing / clock-skew / forged-evidence fixtures match the ABE-E5-01 verdict byte for byte;
//! 4. Duplicate events are idempotent, and late events are placed by occurrence time;
//! 5. All five Runtime views are derived views and declare semantic loss;
//! 6. The Durable Execution recovery shows a boundary only when attempt_id changes (no fabricated recovery).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use abe_conformance::events::Clock;
use abe_conformance::{
    reconstruct_execution_timelines, reconstruct_with_engine_and_payloads, render_runtime_views,
    AdapterDecision, CapabilityScope, CollectedEvent, ConformanceEngine, ConformanceStatus,
    NoopAdapter, NoopToolExecutor, PayloadRepository, ReferenceRuntime, ReferenceRuntimeSource,
    RuntimeEventCollector, RuntimeViewKind,
};
use abe_contract::RuntimeContract;
use abe_core::{Severity, StableId};
use abe_evidence::EvidenceEnvelope;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn contract() -> RuntimeContract {
    let raw = include_str!("../../../examples/tool-agent/generated/tool-agent.contract.json");
    serde_json::from_str(raw).expect("the shipped contract parses")
}

fn fixture_dir(name: &str) -> PathBuf {
    repo_root().join("fixtures/conformance").join(name)
}

fn load_events(name: &str) -> Vec<abe_conformance::RuntimeEvent> {
    let raw = std::fs::read_to_string(fixture_dir(name).join("events.json"))
        .unwrap_or_else(|e| panic!("{name}: events.json readable: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: events.json parses: {e}"))
}

fn load_evidence(name: &str) -> Vec<EvidenceEnvelope> {
    let raw = std::fs::read_to_string(fixture_dir(name).join("evidence.json"))
        .unwrap_or_else(|e| panic!("{name}: evidence.json readable: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: evidence.json parses: {e}"))
}

fn success_events() -> Vec<abe_conformance::RuntimeEvent> {
    let raw = std::fs::read_to_string(
        repo_root().join("examples/tool-agent/fixtures/success/events.json"),
    )
    .expect("success events readable");
    serde_json::from_str(&raw).expect("success events parse")
}

/// A deterministic collection clock: stamps each item with the given timestamp sequence.
fn clock_from(stamps: &[&'static str]) -> impl FnMut() -> String + 'static {
    let mut queue: VecDeque<&'static str> = stamps.iter().copied().collect();
    move || {
        queue
            .pop_front()
            .unwrap_or("2030-01-01T00:00:00Z")
            .to_string()
    }
}

fn collect_with_stamps(
    events: Vec<abe_conformance::RuntimeEvent>,
    stamps: &[&'static str],
) -> Vec<CollectedEvent> {
    let mut collector = RuntimeEventCollector::with_clock(clock_from(stamps));
    let mut source = events;
    collector.collect(&mut source);
    collector.into_collected()
}

fn constant_stamps(count: usize) -> Vec<&'static str> {
    vec!["2030-01-01T00:00:00Z"; count]
}

// ---------------------------------------------------------------------------
// AC1: Rebuild the timeline from real execution events.
// ---------------------------------------------------------------------------

/// Deterministic, auto-incrementing clock for tests.
struct IncrementingClock {
    counter: Arc<AtomicI64>,
}

impl Clock for IncrementingClock {
    fn now(&self) -> String {
        let seconds = self.counter.fetch_add(1, Ordering::SeqCst);
        format!("2026-11-28T10:00:{seconds:02}Z")
    }
    fn clock_source(&self) -> Option<String> {
        Some("test".to_string())
    }
}

#[test]
fn timeline_is_reconstructed_from_real_runtime_events() {
    let counter = Arc::new(AtomicI64::new(0));
    let clock = IncrementingClock {
        counter: Arc::clone(&counter),
    };
    let mut runtime =
        ReferenceRuntime::new(contract(), StableId::new("exec:vis3").expect("valid id"))
            .expect("contract declares an initial state")
            .with_clock(Box::new(clock));

    for target in ["READY", "RUNNING", "WAITING_TOOL"] {
        assert!(
            runtime
                .transition(&StableId::new(target).expect("valid state"))
                .is_allowed(),
            "transition to {target} must be allowed by the contract"
        );
    }
    runtime.grant_capability(
        "tool.read",
        CapabilityScope::new("t1", "p1", "r1", None, "read"),
    );
    runtime.set_adapter(Box::new(NoopAdapter {
        decision: AdapterDecision::Allow,
        healthy: true,
    }));
    let dispatch = runtime.dispatch(
        &StableId::new("dispatch_read_tool").expect("valid action"),
        Some("tc-1"),
        &NoopToolExecutor,
    );
    assert!(
        dispatch.is_allowed(),
        "the granted capability authorises the call"
    );
    for target in ["RUNNING", "COMPLETING", "SUCCEEDED"] {
        assert!(
            runtime
                .transition(&StableId::new(target).expect("valid state"))
                .is_allowed(),
            "transition to {target} must be allowed by the contract"
        );
    }

    // The real execution events are collected by the Collector (collection clock independent of the Runtime clock).
    let mut collector = RuntimeEventCollector::with_clock(clock_from(&constant_stamps(64)));
    let mut source = ReferenceRuntimeSource::new(&runtime);
    let batch = collector.collect(&mut source);
    assert_eq!(batch.accepted, runtime.events().len());
    assert_eq!(batch.duplicates, 0);
    assert_eq!(collector.collected().len(), runtime.events().len());
    assert_eq!(source.delivered(), runtime.events().len());

    let timelines =
        reconstruct_execution_timelines(&contract(), collector.collected(), runtime.evidence());
    assert_eq!(timelines.len(), 1, "one execution id → one timeline");
    let timeline = &timelines[0];

    // Event order = occurrence-time order (the reference Runtime's clock is monotonic).
    let expected_order: Vec<String> = runtime
        .events()
        .iter()
        .map(|event| event.event_id.as_str().to_string())
        .collect();
    let actual_order: Vec<String> = timeline
        .entries
        .iter()
        .map(|entry| entry.event_id().to_string())
        .collect();
    assert_eq!(actual_order, expected_order);
    assert!(timeline.order_established, "all timestamps are parseable");
    assert_eq!(
        timeline.late_events, 0,
        "a monotonic producer has no late events"
    );

    // Durations are computable: each event's offset and the elapsed time to the next event are deterministic second-level values.
    assert_eq!(
        timeline.entries[0].offset_seconds,
        Some(0),
        "the timeline starts at offset zero"
    );
    for (index, entry) in timeline.entries.iter().enumerate() {
        let offset = entry.offset_seconds.expect("offset is known");
        if index > 0 {
            assert!(
                Some(offset) > timeline.entries[index - 1].offset_seconds,
                "occurrence offsets are strictly increasing"
            );
        }
        if index + 1 == timeline.entries.len() {
            assert_eq!(
                entry.duration_seconds, None,
                "the last entry has no successor"
            );
        } else {
            let next_offset = timeline.entries[index + 1]
                .offset_seconds
                .expect("offset is known");
            assert_eq!(
                entry.duration_seconds,
                Some(u64::try_from(next_offset - offset).expect("monotonic")),
                "entry {index} duration is the gap to the next occurrence"
            );
        }
    }
    let span = u64::try_from(
        timeline
            .entries
            .last()
            .and_then(|entry| entry.offset_seconds)
            .expect("last offset is known"),
    )
    .expect("non-negative span");
    assert_eq!(timeline.duration_seconds, Some(span));

    // The verdict matches calling the existing engine directly: the visualization layer does not rewrite the conformance verdict.
    let direct = ConformanceEngine::new().check(&contract(), runtime.events(), runtime.evidence());
    assert_eq!(timeline.conformance, direct);
}

// ---------------------------------------------------------------------------
// AC2: Occurrence time and collection time are recorded separately, and collection time does not affect ordering.
// ---------------------------------------------------------------------------

#[test]
fn occurrence_and_collection_times_are_independent() {
    let events = success_events();
    let expected_order: Vec<String> = events
        .iter()
        .map(|event| event.event_id.as_str().to_string())
        .collect();

    // All collection times are later than the occurrence times (2026-11-28 vs 2030-01-01), and are pairwise distinct.
    let stamps: Vec<&'static str> = vec![
        "2030-01-01T00:00:07Z",
        "2030-01-01T00:00:01Z",
        "2030-01-01T00:00:09Z",
        "2030-01-01T00:00:02Z",
        "2030-01-01T00:00:08Z",
        "2030-01-01T00:00:03Z",
        "2030-01-01T00:00:04Z",
    ];
    let collected = collect_with_stamps(events.clone(), &stamps);
    let timeline = reconstruct_execution_timelines(&contract(), &collected, &[]);
    let timeline = &timeline[0];

    for entry in &timeline.entries {
        assert_ne!(
            entry.occurred_at, entry.collected_at,
            "occurrence and collection timestamps are independent fields"
        );
        assert_eq!(entry.occurred_at, entry.event.observed_at);
        assert!(
            entry.collected_at.starts_with("2030-01-01T00:00:"),
            "the collection clock is the injected one: {}",
            entry.collected_at
        );
        assert!(entry.occurred_at.starts_with("2026-11-28T10:00:"));
    }

    // Out-of-order collection times do not affect event order: order is determined only by observed_at.
    assert_eq!(
        timeline
            .entries
            .iter()
            .map(|entry| entry.event_id().to_string())
            .collect::<Vec<_>>(),
        expected_order
    );
    assert!(timeline.order_established);
    assert_eq!(
        timeline.late_events, 0,
        "arrival ≠ occurrence: nothing is late here"
    );

    // After swapping in a different collection clock (reversed), the event order / offsets / durations are entirely unchanged,
    // and the provenance digest is also **unchanged** -- proving collection time participates in neither ordering nor the digest
    // (QA-004: the digest is the identity of the event set, reproducible across runs).
    let reversed_stamps: Vec<&'static str> = stamps.iter().rev().copied().collect();
    let recollected = collect_with_stamps(events, &reversed_stamps);
    let same_timeline = reconstruct_execution_timelines(&contract(), &recollected, &[]);
    let same_timeline = &same_timeline[0];
    assert_ne!(
        timeline.entries[0].collected_at, same_timeline.entries[0].collected_at,
        "the two collections must use different clocks, otherwise the equality below is vacuous"
    );
    assert_eq!(
        timeline
            .entries
            .iter()
            .map(|entry| (
                entry.event_id().to_string(),
                entry.offset_seconds,
                entry.duration_seconds
            ))
            .collect::<Vec<_>>(),
        same_timeline
            .entries
            .iter()
            .map(|entry| (
                entry.event_id().to_string(),
                entry.offset_seconds,
                entry.duration_seconds
            ))
            .collect::<Vec<_>>()
    );
    assert_eq!(timeline.source_digest, same_timeline.source_digest);
}

#[test]
fn source_digest_is_reproducible_across_runs_of_the_same_event_set() {
    // QA-004: the same events once produced different digests across two CLI runs (the collection time was wall-clock).
    // The digest now covers only the identity of the event set, so two collections (different collection clocks) must yield the same digest;
    // conversely, a trajectory with a changed arrival order must give a different digest, proving the digest is not a constant.
    let events = success_events();
    let occurrence_order: Vec<String> = events
        .iter()
        .map(|event| event.event_id.as_str().to_string())
        .collect();

    let first = collect_with_stamps(events.clone(), &constant_stamps(16));
    let second = collect_with_stamps(events.clone(), &vec!["2031-06-01T12:34:56Z"; 16]);
    let first_timeline = reconstruct_execution_timelines(&contract(), &first, &[]);
    let second_timeline = reconstruct_execution_timelines(&contract(), &second, &[]);
    let first_timeline = &first_timeline[0];
    let second_timeline = &second_timeline[0];

    assert_ne!(
        first_timeline.entries[0].collected_at, second_timeline.entries[0].collected_at,
        "the two runs must really differ in collection time"
    );
    for timeline in [first_timeline, second_timeline] {
        assert_eq!(
            timeline
                .entries
                .iter()
                .map(|entry| entry.event_id().to_string())
                .collect::<Vec<_>>(),
            occurrence_order,
            "both runs reconstruct the same execution"
        );
    }
    assert_eq!(
        first_timeline.source_digest, second_timeline.source_digest,
        "the source digest is the event-set identity: collection time must not leak into it"
    );

    let mut reversed = events;
    reversed.reverse();
    let reversed_collected = collect_with_stamps(reversed, &constant_stamps(16));
    let reversed_timelines = reconstruct_execution_timelines(&contract(), &reversed_collected, &[]);
    assert_ne!(
        first_timeline.source_digest, reversed_timelines[0].source_digest,
        "a different arrival order is a different trace, so the digest must differ"
    );
}

#[test]
fn arrival_order_reversal_does_not_change_occurrence_order() {
    let mut events = success_events();
    events.reverse();
    let collected = collect_with_stamps(events, &constant_stamps(16));
    let timelines = reconstruct_execution_timelines(&contract(), &collected, &[]);
    let timeline = &timelines[0];

    let occurred: Vec<&str> = timeline
        .entries
        .iter()
        .map(|entry| entry.occurred_at.as_str())
        .collect();
    let mut sorted = occurred.clone();
    sorted.sort_unstable();
    assert_eq!(
        occurred, sorted,
        "the timeline is ordered by occurrence time"
    );
    assert!(
        timeline.out_of_order,
        "declaring events in reverse is out of order"
    );
    assert_eq!(
        timeline.late_events, 6,
        "every event after the first arrives late"
    );

    // Lateness is computed against the maximum occurrence time of already-collected events; e6 occurs at 10:00:05,
    // but e7 (10:00:06) was already seen at collection time, so it is 1 second late.
    let late = timeline
        .entries
        .iter()
        .find(|entry| entry.event_id() == "e6")
        .expect("e6 present");
    assert!(late.late);
    assert_eq!(late.late_by_seconds, Some(1));
}

// ---------------------------------------------------------------------------
// AC3: Negative fixtures match the existing verdict.
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize)]
struct ExpectedFile {
    expected_status: String,
    expected_diagnostics: Vec<ExpectedDiagnostic>,
}

#[derive(Debug, serde::Deserialize)]
struct ExpectedDiagnostic {
    code: String,
    severity: String,
    category: String,
    #[serde(default)]
    element_refs: Vec<String>,
}

fn load_expected(name: &str) -> ExpectedFile {
    let raw = std::fs::read_to_string(
        repo_root()
            .join("fixtures/expected-diagnostics")
            .join(format!("{name}.json")),
    )
    .unwrap_or_else(|e| panic!("{name}: expected diagnostics readable: {e}"));
    serde_json::from_str(&raw).expect("expectation parses")
}

struct FixturePayloads {
    root: PathBuf,
}

impl PayloadRepository for FixturePayloads {
    fn payload(&self, payload_ref: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(payload_ref)).ok()
    }
}

fn serialized(status: ConformanceStatus) -> String {
    serde_json::to_value(status)
        .expect("status serialises")
        .as_str()
        .expect("status is a string")
        .to_string()
}

#[test]
fn abe_e5_01_negative_fixtures_keep_their_existing_judgement() {
    for name in [
        "out-of-order-events",
        "missing-events",
        "clock-skew",
        "forged-digest",
        "trust-escalation",
    ] {
        let expected = load_expected(name);
        let events = load_events(name);
        let evidence = load_evidence(name);
        let collected = collect_with_stamps(events.clone(), &constant_stamps(events.len() + 1));
        let engine = ConformanceEngine::new();

        let (timeline_status, diagnostics) = if name == "forged-digest" {
            let payloads = FixturePayloads {
                root: fixture_dir(name),
            };
            let timelines = reconstruct_with_engine_and_payloads(
                &engine,
                &contract(),
                &collected,
                &evidence,
                &payloads,
            );
            assert_eq!(timelines.len(), 1, "{name}: one timeline");
            assert_eq!(
                timelines[0].conformance,
                engine.check_with_payloads(&contract(), &events, &evidence, &payloads),
                "{name}: the timeline must carry the existing judgement verbatim"
            );
            (
                timelines[0].status(),
                timelines[0].conformance.diagnostics.clone(),
            )
        } else {
            let timelines = reconstruct_execution_timelines(&contract(), &collected, &evidence);
            assert_eq!(timelines.len(), 1, "{name}: one timeline");
            assert_eq!(
                timelines[0].conformance,
                engine.check(&contract(), &events, &evidence),
                "{name}: the timeline must carry the existing judgement verbatim"
            );
            (
                timelines[0].status(),
                timelines[0].conformance.diagnostics.clone(),
            )
        };

        assert_eq!(
            serialized(timeline_status),
            expected.expected_status,
            "{name}: status must match the existing judgement"
        );
        assert_ne!(
            timeline_status,
            ConformanceStatus::Conforming,
            "{name}: a negative fixture must not become CONFORMANT through the timeline"
        );
        for want in &expected.expected_diagnostics {
            let found = diagnostics.iter().any(|diagnostic| {
                diagnostic.code.to_string() == want.code
                    && diagnostic.severity.as_str() == want.severity
                    && diagnostic.category.as_str() == want.category
                    && diagnostic.severity == Severity::Error
                    && want
                        .element_refs
                        .iter()
                        .all(|reference| diagnostic.element_refs.contains(reference))
            });
            assert!(
                found,
                "{name}: missing diagnostic {} {} {} (actual: {:?})",
                want.code,
                want.severity,
                want.category,
                diagnostics
                    .iter()
                    .map(|diagnostic| (diagnostic.code.to_string(), diagnostic.severity.as_str()))
                    .collect::<Vec<_>>()
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Duplicates / lateness
// ---------------------------------------------------------------------------

#[test]
fn duplicate_events_are_idempotent_and_flagged() {
    let events = success_events();
    let duplicate = events[3].clone();
    let mut batch = events.clone();
    batch.insert(4, duplicate.clone());

    let mut collector = RuntimeEventCollector::with_clock(clock_from(&constant_stamps(16)));
    let mut source = batch;
    let result = collector.collect(&mut source);
    assert_eq!(result.accepted, events.len());
    assert_eq!(result.duplicates, 1);
    assert_eq!(collector.duplicate_event_ids().len(), 1);
    assert_eq!(
        collector.duplicate_event_ids()[0],
        duplicate.event_id.as_str()
    );
    assert!(collector.diagnostics().iter().any(|diagnostic| {
        diagnostic.code.to_string() == "ABE-CONF-012" && diagnostic.severity == Severity::Warning
    }));

    // The same event_id across different executions is not a duplicate: the identity is (execution_id, event_id).
    let mut other = duplicate.clone();
    other.execution_id = StableId::new("exec-2").expect("valid id");
    let mut collector = RuntimeEventCollector::with_clock(clock_from(&constant_stamps(4)));
    let mut source = vec![duplicate, other];
    let result = collector.collect(&mut source);
    assert_eq!(result.accepted, 2);
    assert_eq!(result.duplicates, 0);

    // Defensive deduplication: building the trajectory directly bypassing the Collector also does not double-insert.
    let collected = collect_with_stamps(events.clone(), &constant_stamps(16));
    let mut tampered = collected.clone();
    tampered.insert(2, collected[1].clone());
    let timelines = reconstruct_execution_timelines(&contract(), &tampered, &[]);
    assert_eq!(timelines[0].entries.len(), events.len());
    assert!(timelines[0]
        .collection_diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.to_string() == "ABE-CONF-012"));
}

#[test]
fn late_events_arriving_in_a_second_batch_are_reordered_by_occurrence() {
    let events = load_events("out-of-order-events");
    let mut collector = RuntimeEventCollector::with_clock(clock_from(&constant_stamps(16)));

    // First batch: e1..e3 (declaration order); second batch: the late e4..e7.
    let mut first: Vec<abe_conformance::RuntimeEvent> = events[..3].to_vec();
    collector.collect(&mut first);
    let mut second: Vec<abe_conformance::RuntimeEvent> = events[3..].to_vec();
    collector.collect(&mut second);

    let timelines = reconstruct_execution_timelines(&contract(), collector.collected(), &[]);
    let timeline = &timelines[0];
    let order: Vec<&str> = timeline
        .entries
        .iter()
        .map(|entry| entry.event_id())
        .collect();
    assert_eq!(order, ["e1", "e2", "e4", "e5", "e6", "e3", "e7"]);
    // e3 (10:00:06) arrives first, turning the subsequently arriving e4/e5/e6 into late events.
    assert_eq!(timeline.late_events, 3);
    let e4 = timeline
        .entries
        .iter()
        .find(|entry| entry.event_id() == "e4")
        .expect("e4 present");
    assert!(e4.late, "e4 arrives after e3 but occurred earlier");
    assert_eq!(e4.late_by_seconds, Some(3));
    assert!(timeline.has_diagnostic(abe_diagnostics::DiagnosticCategory::Conformance, 13));
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

#[test]
fn runtime_views_are_derived_and_declare_semantic_losses() {
    let events = success_events();
    let collected = collect_with_stamps(events, &constant_stamps(16));
    let timelines = reconstruct_execution_timelines(&contract(), &collected, &[]);
    let timeline = &timelines[0];
    let views = render_runtime_views(timeline);
    assert_eq!(views.len(), RuntimeViewKind::all().len());

    for view in &views {
        assert!(
            view.is_derived_view,
            "every runtime view is a derived projection"
        );
        assert!(
            !view.known_semantic_losses.is_empty(),
            "{} must declare what it cannot express",
            view.kind.as_str()
        );
        assert_eq!(view.source_trace_digest, timeline.source_digest.as_str());
        assert!(!view.content.trim().is_empty());
        assert_eq!(view.execution_id, timeline.execution_id);
    }

    let timeline_view = &views[0];
    assert!(timeline_view.content.starts_with("flowchart LR"));
    for entry in &timeline.entries {
        assert!(
            timeline_view
                .content
                .contains(&format!("{} state_transition", entry.event_id()))
                || timeline_view
                    .content
                    .contains(&format!("{} tool_call", entry.event_id())),
            "timeline view must list every event"
        );
    }

    let sequence = &views[1];
    assert!(sequence.content.starts_with("sequenceDiagram"));
    assert!(sequence.content.contains("participant R as Runtime"));
    assert!(sequence.content.contains("dispatch_read_tool"));

    let state = &views[2];
    assert!(state.content.starts_with("stateDiagram-v2"));
    assert!(state.content.contains("CREATED --> READY"));
    assert!(state.content.contains("TR-001"));

    let tools = &views[3];
    assert!(tools.content.starts_with("flowchart TD"));
    assert!(tools.content.contains("dispatch_read_tool"));
    assert!(tools.content.contains("tc-1"));
    // QA-005: no longer satisfied with "the list is non-empty". This loss declaration is a contract clause of the tool-trajectory view
    // (the arrows only express occurrence order; there is no causal edge between a rejection and the calls it blocks); deleting it must make this case fail.
    const NO_CAUSALITY: &str = "arrows chain events in occurrence order only: a rejection is not causally linked to the call it blocked";
    assert!(
        tools
            .known_semantic_losses
            .iter()
            .any(|loss| loss == NO_CAUSALITY),
        "tool_trace must declare that arrows carry occurrence order only: {:?}",
        tools.known_semantic_losses
    );

    let recovery = &views[4];
    assert!(recovery.content.starts_with("flowchart TD"));
    assert!(
        recovery
            .content
            .contains("no durable recovery boundary observed"),
        "the success fixture carries no attempt metadata, so no recovery may be claimed"
    );
}

#[test]
fn tool_trace_keeps_occurrence_order_when_a_rejection_precedes_a_call() {
    // QA-002 regression: render_tool_trace used to iterate all ToolCall first, then all
    // ActionRejected, reordering across classes; here we pin "rejection (10:00:01) precedes the call (10:00:05)"
    // which must be presented in the occurrence order of timeline.entries (equivalent to evt-1/evt-5 of a real `abe run` artifact).
    let raw = std::fs::read_to_string(
        repo_root().join("fixtures/vis/runtime/rejection-before-call-events.json"),
    )
    .expect("rejection-before-call fixture readable");
    let events: Vec<abe_conformance::RuntimeEvent> =
        serde_json::from_str(&raw).expect("rejection-before-call fixture parses");
    let collected = collect_with_stamps(events, &constant_stamps(8));
    let timelines = reconstruct_execution_timelines(&contract(), &collected, &[]);
    let timeline = &timelines[0];

    let order: Vec<&str> = timeline
        .entries
        .iter()
        .map(|entry| entry.event_id())
        .collect();
    assert_eq!(
        order,
        ["tr1", "rej1", "tr2", "call1"],
        "the timeline itself is ordered by occurrence time"
    );

    let tools = abe_conformance::render_runtime_view(RuntimeViewKind::ToolTrace, timeline);
    let rejection_at = tools
        .content
        .find("rejected dispatch_write_tool")
        .unwrap_or_else(|| panic!("rejection node must be rendered:\n{}", tools.content));
    let call_at = tools
        .content
        .find("dispatch_read_tool tc-qa-1")
        .unwrap_or_else(|| panic!("call node must be rendered:\n{}", tools.content));
    assert!(
        rejection_at < call_at,
        "tool_trace must keep occurrence order (rejection @10:00:01 before call @10:00:05):\n{}",
        tools.content
    );
    assert!(
        tools.content.contains("reject0 --> call0"),
        "nodes are chained in occurrence order:\n{}",
        tools.content
    );
    assert!(
        !tools.content.contains("call0 -.-> reject0"),
        "a later call must not be drawn as preceding the earlier rejection:\n{}",
        tools.content
    );
}

#[test]
fn tool_trace_paints_rejected_nodes_with_the_rejected_style() {
    // QA-005: rejection nodes must be stylistically distinguishable from call nodes -- there must be a `classDef rejected`,
    // and that style must be attached to the rejection nodes. Deleting either the definer or the `class reject0 rejected` line
    // makes this case fail on its own.
    let raw = std::fs::read_to_string(
        repo_root().join("fixtures/vis/runtime/rejection-before-call-events.json"),
    )
    .expect("rejection-before-call fixture readable");
    let events: Vec<abe_conformance::RuntimeEvent> =
        serde_json::from_str(&raw).expect("rejection-before-call fixture parses");
    let collected = collect_with_stamps(events, &constant_stamps(8));
    let timelines = reconstruct_execution_timelines(&contract(), &collected, &[]);
    let tools = abe_conformance::render_runtime_view(RuntimeViewKind::ToolTrace, &timelines[0]);

    assert!(
        tools
            .content
            .contains("reject0[\"rejected dispatch_write_tool"),
        "the rejection node must be rendered:\n{}",
        tools.content
    );
    assert!(
        tools
            .content
            .contains("classDef rejected fill:#ffe3e3,stroke:#c92a2a,color:#1a1a1a"),
        "the rejected style must be defined:\n{}",
        tools.content
    );
    assert!(
        tools.content.contains("class reject0 rejected"),
        "the rejection node must carry the rejected style:\n{}",
        tools.content
    );
    assert!(
        !tools.content.contains("class call0 rejected"),
        "a vetted tool call must not be painted as rejected:\n{}",
        tools.content
    );
}

#[test]
fn recovery_view_shows_attempt_boundaries() {
    let raw =
        std::fs::read_to_string(repo_root().join("fixtures/vis/runtime/recovery-events.json"))
            .expect("recovery fixture readable");
    let events: Vec<abe_conformance::RuntimeEvent> =
        serde_json::from_str(&raw).expect("recovery fixture parses");
    let collected = collect_with_stamps(events, &constant_stamps(16));
    let timelines = reconstruct_execution_timelines(&contract(), &collected, &[]);
    let timeline = &timelines[0];

    let recovery = abe_conformance::render_runtime_view(RuntimeViewKind::Recovery, timeline);
    assert!(recovery.content.contains("attempt-1 (4 event(s))"));
    assert!(recovery.content.contains("attempt-2 (5 event(s))"));
    assert!(recovery.content.contains("resume / retry"));
    assert!(recovery
        .content
        .contains("recovery boundaries (attempt_id changes): 1"));

    let tools = abe_conformance::render_runtime_view(RuntimeViewKind::ToolTrace, timeline);
    assert!(
        tools.content.contains("retry: dispatch_read_tool"),
        "the repeated action in attempt-2 is shown as a retry"
    );
}

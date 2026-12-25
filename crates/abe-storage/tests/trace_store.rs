//! Execution Trace Store acceptance tests (ABE-VIS-001 §9 Phase 3).
//!
//! Assert that trace events can be persisted, appended idempotently, and round-trip unchanged by collection arrival sequence;
//! neither "occurrence time" nor "collection time" may be lost or swapped at the storage layer.

use abe_conformance::{RuntimeEvent, RuntimeEventCollector, RuntimeEventKind};
use abe_core::StableId;
use abe_storage::TraceStore;

fn event(id: &str, execution: &str, kind: RuntimeEventKind, observed_at: &str) -> RuntimeEvent {
    RuntimeEvent {
        event_id: StableId::new(id).expect("valid event id"),
        seq: 0,
        kind,
        execution_id: StableId::new(execution).expect("valid execution id"),
        attempt_id: None,
        tool_call_id: None,
        event_time: observed_at.to_string(),
        observed_at: observed_at.to_string(),
        persisted_at: None,
        clock_source: None,
        behavior_element_refs: vec!["state:CREATED".to_string()],
        source_state: None,
        target_state: None,
        action_id: None,
        producer: None,
    }
}

fn collected() -> Vec<abe_conformance::CollectedEvent> {
    let events = vec![
        event(
            "e1",
            "exec-1",
            RuntimeEventKind::StateTransition,
            "2026-11-28T10:00:00Z",
        ),
        event(
            "e2",
            "exec-1",
            RuntimeEventKind::ToolCall,
            "2026-11-28T10:00:01Z",
        ),
        event(
            "e3",
            "exec-1",
            RuntimeEventKind::ExecutionCompleted,
            "2026-11-28T10:00:02Z",
        ),
        event(
            "e1",
            "exec-2",
            RuntimeEventKind::StateTransition,
            "2026-11-28T10:00:00Z",
        ),
        event(
            "e2",
            "exec-2",
            RuntimeEventKind::StateTransition,
            "2026-11-28T10:00:01Z",
        ),
    ];
    let mut collector = RuntimeEventCollector::with_clock(|| "2030-01-01T00:00:00Z".to_string());
    let mut source = events;
    collector.collect(&mut source);
    collector.into_collected()
}

#[test]
fn trace_events_round_trip_with_both_timestamps() {
    let store = TraceStore::in_memory().expect("in-memory trace store opens");
    let events = collected();
    let exec_1: Vec<_> = events
        .iter()
        .filter(|event| event.event.execution_id.as_str() == "exec-1")
        .cloned()
        .collect();
    let exec_2: Vec<_> = events
        .iter()
        .filter(|event| event.event.execution_id.as_str() == "exec-2")
        .cloned()
        .collect();

    assert_eq!(store.append(&exec_1).expect("append exec-1"), 3);
    assert_eq!(store.append(&exec_2).expect("append exec-2"), 2);
    assert_eq!(store.count("exec-1").expect("count exec-1"), 3);

    let loaded = store.load("exec-1").expect("load exec-1");
    assert_eq!(loaded, exec_1, "the stored trace must round-trip verbatim");

    for event in &loaded {
        assert_ne!(
            event.occurred_at(),
            event.collected_at(),
            "storage must keep occurrence and collection timestamps apart"
        );
        assert_eq!(event.occurred_at(), event.event.observed_at);
        assert_eq!(event.collected_at(), "2030-01-01T00:00:00Z");
    }
    assert_eq!(
        store.executions().expect("executions"),
        vec!["exec-1".to_string(), "exec-2".to_string()]
    );
}

#[test]
fn appending_is_idempotent_per_execution_and_event() {
    let store = TraceStore::in_memory().expect("in-memory trace store opens");
    let events = collected();
    assert_eq!(store.append(&events).expect("first append"), 5);
    assert_eq!(store.append(&events).expect("second append"), 0);
    assert_eq!(store.count("exec-1").expect("count"), 3);
    assert_eq!(store.count("exec-2").expect("count"), 2);
    assert_eq!(store.load("exec-1").expect("load"), events[..3].to_vec());
}

#[test]
fn failed_append_leaves_no_partial_rows() {
    // QA-003: the second row of the batch has arrival_seq = u64::MAX, which cannot be represented as a SQLite INTEGER,
    // so the write must fail. The whole batch must roll back -- otherwise replay would treat a half trace as a complete collection.
    let store = TraceStore::in_memory().expect("in-memory trace store opens");
    let batch: Vec<abe_conformance::CollectedEvent> = collected()
        .into_iter()
        .filter(|event| event.event.execution_id.as_str() == "exec-1")
        .take(2)
        .collect();
    assert_eq!(batch.len(), 2, "the fixture must provide two exec-1 events");

    let mut damaged = batch.clone();
    damaged[1].arrival_seq = u64::MAX;

    let error = store.append(&damaged).expect_err("the batch must fail");
    assert!(
        error.to_string().contains("arrival_seq out of range"),
        "unexpected error: {error}"
    );
    assert_eq!(
        store.count("exec-1").expect("count exec-1"),
        0,
        "a failed batch must not persist any row"
    );
    assert!(
        store.executions().expect("executions").is_empty(),
        "a failed batch must not register the execution"
    );

    // After rollback the connection remains usable: fix arrival_seq and write the same batch as a whole.
    assert_eq!(store.append(&batch).expect("retry after rollback"), 2);
    assert_eq!(store.count("exec-1").expect("count exec-1"), 2);
    assert_eq!(store.load("exec-1").expect("load exec-1"), batch);
}

#[test]
fn trace_store_persists_across_reopen() {
    let path = std::env::temp_dir().join(format!(
        "abe-trace-store-{}-{}.sqlite",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0)
    ));
    let events = collected();

    {
        let store = TraceStore::open(&path).expect("file trace store opens");
        assert_eq!(store.append(&events).expect("append"), 5);
    }
    let reopened = TraceStore::open(&path).expect("file trace store reopens");
    assert_eq!(reopened.load("exec-1").expect("load"), events[..3].to_vec());
    assert_eq!(reopened.executions().expect("executions").len(), 2);
    assert!(reopened
        .load("exec-unknown")
        .expect("load unknown")
        .is_empty());

    let _ = std::fs::remove_file(&path);
}

//! Negative test cases for the audit remediation (ABE-005 / ABE-006).
//!
//! Both criteria must be proven by the **real verdict path**, not by comments:
//! - ABE-005: when an event declares `behavior_element_refs` but a referenced target does not exist,
//!   conformance must not be judged `CONFORMANT`, and `ABE-CONF-018` must be emitted;
//! - ABE-006: an empty event stream is not "conformant"; `INCONCLUSIVE` and `ABE-CONF-019` must be emitted.

use std::path::{Path, PathBuf};

use abe_conformance::{
    ConformanceEngine, ConformanceStatus, ElementRefResolver, RuntimeEvent, RuntimeEventKind,
};
use abe_contract::RuntimeContract;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn contract() -> RuntimeContract {
    let path = repo_root().join("examples/tool-agent/generated/tool-agent.contract.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&raw).expect("the shipped contract parses")
}

fn success_events() -> Vec<RuntimeEvent> {
    let path = repo_root().join("fixtures/vis/runtime/events.json");
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(events) = serde_json::from_str::<Vec<RuntimeEvent>>(&raw) {
            if !events.is_empty() {
                return events;
            }
        }
    }
    // Fall back to one valid observation constructed in-process (independent of optional fixtures).
    vec![RuntimeEvent {
        event_id: abe_core::StableId::new("ev-1").expect("valid id"),
        seq: 1,
        kind: RuntimeEventKind::ActionDispatched,
        execution_id: abe_core::StableId::new("exec:1").expect("valid id"),
        attempt_id: None,
        tool_call_id: None,
        event_time: "2026-11-29T00:00:00Z".to_string(),
        observed_at: "2026-11-29T00:00:00Z".to_string(),
        persisted_at: None,
        clock_source: None,
        behavior_element_refs: vec!["action:validate_request".to_string()],
        source_state: None,
        target_state: None,
        action_id: Some(abe_core::StableId::new("validate_request").expect("valid id")),
        producer: None,
    }]
}

/// ABE-006: without observations there is no verdict.
#[test]
fn empty_event_stream_is_inconclusive_not_conformant() {
    let contract = contract();
    let report = ConformanceEngine::new().check(&contract, &[], &[]);

    assert_eq!(
        report.status,
        ConformanceStatus::Inconclusive,
        "An empty event stream must not be judged CONFORMANT, actual {:?}, diagnostics: {:?}",
        report.status,
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-CONF-019" && d.is_blocking()),
        "A blocking-level `ABE-CONF-019` must be emitted: {:?}",
        report.diagnostics
    );
    assert!(
        report
            .assurance_note
            .as_deref()
            .unwrap_or_default()
            .contains("insufficient information"),
        "The verdict explanation must reflect that the evidence is insufficient: {:?}",
        report.assurance_note
    );
}

/// ABE-005: references are non-empty but a target does not exist -- traceability fails, so it cannot be judged conformant.
#[test]
fn unresolvable_element_reference_blocks_conformance() {
    let contract = contract();
    let mut events = success_events();
    events[0]
        .behavior_element_refs
        .push("action:does-not-exist".to_string());

    let report = ConformanceEngine::new().check(&contract, &events, &[]);

    assert_ne!(
        report.status,
        ConformanceStatus::Conforming,
        "An unresolvable reference must not be judged CONFORMANT"
    );
    let unresolved: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.code.to_string() == "ABE-CONF-018")
        .collect();
    assert_eq!(
        unresolved.len(),
        1,
        "Exactly one `ABE-CONF-018` must be emitted: {:?}",
        report.diagnostics
    );
    assert!(
        unresolved[0].message.contains("action:does-not-exist"),
        "The diagnostic must name the literal reference: {}",
        unresolved[0].message
    );
    assert!(
        unresolved[0]
            .element_refs
            .iter()
            .any(|r| r == "action:does-not-exist"),
        "The diagnostic must attach the reference as element_ref: {:?}",
        unresolved[0].element_refs
    );
}

/// ABE-005: a reference points to evidence that was not committed -- likewise not traceable.
#[test]
fn evidence_reference_to_absent_envelope_is_unresolved() {
    let contract = contract();
    let mut events = success_events();
    events[0]
        .behavior_element_refs
        .push("evidence:ev-never-supplied".to_string());

    let report = ConformanceEngine::new().check(&contract, &events, &[]);
    assert_ne!(report.status, ConformanceStatus::Conforming);
    assert!(
        report.diagnostics.iter().any(
            |d| d.code.to_string() == "ABE-CONF-018" && d.message.contains("ev-never-supplied")
        ),
        "A missing evidence target must report `ABE-CONF-018`: {:?}",
        report.diagnostics
    );
}

/// Positive control: all references in the real fixtures resolve (otherwise "all traceable" is meaningless).
#[test]
fn shipped_fixture_references_all_resolve() {
    let contract = contract();
    let events = success_events();
    let resolver = ElementRefResolver::new(&contract, &events, &[]);
    let unresolved = resolver.unresolved();
    assert!(
        unresolved.is_empty(),
        "The in-repo fixtures must not contain unresolvable references: {unresolved:?}"
    );
}

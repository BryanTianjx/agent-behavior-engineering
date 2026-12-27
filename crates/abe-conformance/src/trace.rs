//! Execution trajectory reconstruction: Runtime event collection, dual occurrence/collection times, and the execution timeline (ABE-VIS-001 §3.3, §9 Phase 3).
//!
//! This module is the **read side**: it consumes the [`RuntimeEvent`]s the Runtime has already produced and projects them into a
//! auditable execution timeline; it neither rewrites events nor writes back to Runtime state.
//!
//! Three time concepts that must not be conflated:
//!
//! | Concept | Carrier | Meaning |
//! | --- | --- | --- |
//! | **Occurrence time** | `RuntimeEvent::observed_at` | The moment the Runtime observed the fact, given by the event producer |
//! | **Collection time** | [`CollectedEvent::collected_at`] | The moment the Collector obtained the event |
//! | **Arrival sequence** | [`CollectedEvent::arrival_seq`] | The collection order, used for stable sorting and lateness judgement |
//!
//! The timeline is **sorted by occurrence time**; collection time is used only for diagnostics (collection lag, late events),
//! and does not participate in ordering. The two may differ, and differing does not change event order.
//!
//! # Identity convention of the source digest (`source_digest`)
//!
//! The timeline's [`ExecutionTimeline::source_digest`] is the **event-set identity**: determined by the execution id,
//! event id, arrival sequence, occurrence time, and event kind; it **does not include collection time**.
//! Therefore the same event input (same arrival sequence) yields the same digest in any run, which can be used to
//! cross-check the "view ↔ trajectory" correspondence across runs; collection time appears only in timeline entries and collection diagnostics,
//! and does not participate in identity (QA-004).
//!
//! # Reuse the existing verdict, no parallel machinery
//!
//! Out-of-order, missing, clock-skew, and duplicate-id handling all reuse the ABE-E5-01 judgement:
//! the timeline embeds the [`ConformanceReport`] produced by [`ConformanceEngine`],
//! and the diagnostic codes (`ABE-CONF-011/012/013/014/015/016/017`) match `abe conformance` exactly.
//! The visualization layer **must not** upgrade `PARTIAL` / `INCONCLUSIVE` to a pass —
//! [`ExecutionTimeline::conformance`] is the verdict carried over verbatim.
//!
//! Duplicate events follow the same "idempotent duplicate-id ignore" rule (the `ABE-CONF-012` family):
//! for the same `(execution_id, event_id)` only the first collected record is kept,
//! and later duplicates are dropped leaving a warning-level diagnostic.
//!
//! # fail-closed
//!
//! When `observed_at` is unparsable, [`ExecutionTimeline::order_established`] is `false`,
//! the event falls back to arrival order at the end, and the `ABE-CONF-013` error diagnostic is kept.
//! This module does **not** treat an unparsable timestamp as "time consistent".

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use abe_contract::RuntimeContract;
use abe_core::{Digest, StableId};
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_evidence::EvidenceEnvelope;

use crate::events::{RuntimeEvent, RuntimeEventKind};
use crate::report::{
    ConformanceEngine, ConformanceReport, ConformanceStatus, PayloadRepository, Violation,
};
use crate::runtime::ReferenceRuntime;
use crate::timeline;

/// One collected Runtime event.
///
/// `event.observed_at` and `collected_at` are **two independent fields**:
/// the former is the occurrence time, the latter the collection time. Any attempt to substitute one for the other in
/// ordering / judgement would break this module's time semantics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedEvent {
    /// The Runtime event body (`observed_at` is the occurrence time).
    pub event: RuntimeEvent,
    /// Collection time (the moment the Collector observed the event, RFC 3339 UTC).
    pub collected_at: String,
    /// Collection arrival sequence (1-based; strictly increasing within one execution).
    pub arrival_seq: u64,
}

impl CollectedEvent {
    /// Event occurrence time (self-reported by the Runtime).
    pub fn occurred_at(&self) -> &str {
        &self.event.observed_at
    }

    /// Collection time (stamped by the Collector).
    pub fn collected_at(&self) -> &str {
        &self.collected_at
    }

    /// Event identifier.
    pub fn event_id(&self) -> &StableId {
        &self.event.event_id
    }
}

/// Runtime event source.
///
/// Collection is incremental: each [`RuntimeEventSource::drain`] returns only the events new since the previous call.
/// Implementations must not deliver the same event twice; duplicates are still ignored idempotently by the Collector,
/// but that is a fallback, not something to rely on.
pub trait RuntimeEventSource {
    /// Take the currently available new events (may be empty).
    fn drain(&mut self) -> Vec<RuntimeEvent>;
}

impl RuntimeEventSource for Vec<RuntimeEvent> {
    fn drain(&mut self) -> Vec<RuntimeEvent> {
        std::mem::take(self)
    }
}

/// Incremental event source over the Reference Runtime (real execution events).
///
/// `ReferenceRuntime` is an append-only event stream; this adapter uses a cursor so each batch delivers only new events.
pub struct ReferenceRuntimeSource<'a> {
    runtime: &'a ReferenceRuntime,
    cursor: usize,
}

impl<'a> ReferenceRuntimeSource<'a> {
    /// Start collecting from the beginning of the Reference Runtime's event stream.
    pub fn new(runtime: &'a ReferenceRuntime) -> Self {
        Self { runtime, cursor: 0 }
    }

    /// Number of events delivered.
    pub fn delivered(&self) -> usize {
        self.cursor
    }
}

impl RuntimeEventSource for ReferenceRuntimeSource<'_> {
    fn drain(&mut self) -> Vec<RuntimeEvent> {
        let events = self.runtime.events();
        let batch = events[self.cursor..].to_vec();
        self.cursor = events.len();
        batch
    }
}

/// Result of one collection batch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionBatch {
    /// Number of events accepted in this batch (after de-duplication).
    pub accepted: usize,
    /// Number of duplicate events idempotently ignored in this batch.
    pub duplicates: usize,
    /// Collection time of the last stamp in this batch (empty string when there were no events).
    pub collected_at: String,
}

/// Runtime event collector.
///
/// - Stamps each event with a collection time and arrival sequence;
/// - De-duplicates idempotently by `(execution_id, event_id)` (only the first duplicate id within one execution is kept);
/// - Records duplicate-event diagnostics (the `ABE-CONF-012` family: idempotent duplicate-id ignore).
///
/// The default clock is system UTC time; tests can inject a deterministic clock
/// ([`RuntimeEventCollector::with_clock`]), thereby separating "occurrence time" from "collection time".
pub struct RuntimeEventCollector {
    collected: Vec<CollectedEvent>,
    diagnostics: Vec<Diagnostic>,
    duplicate_event_ids: Vec<String>,
    next_arrival_seq: u64,
    clock: Box<dyn FnMut() -> String>,
}

impl Default for RuntimeEventCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeEventCollector {
    /// Construct a collector using the system clock.
    pub fn new() -> Self {
        Self::with_clock(|| {
            // ClockUnavailable: do not fabricate a valid-looking timestamp.
            // `String::default()` is empty, which signals that collection time
            // is unavailable; consumers (timeline.rs) skip lag computation for
            // unparsable collected_at instead of mistaking it for a real event
            // time.
            crate::timeline::now_rfc3339().unwrap_or_default()
        })
    }

    /// Construct a collector using an injected clock.
    pub fn with_clock(clock: impl FnMut() -> String + 'static) -> Self {
        Self {
            collected: Vec::new(),
            diagnostics: Vec::new(),
            duplicate_event_ids: Vec::new(),
            next_arrival_seq: 0,
            clock: Box::new(clock),
        }
    }

    /// Collect all events currently available from one event source.
    pub fn collect(&mut self, source: &mut dyn RuntimeEventSource) -> CollectionBatch {
        let batch = source.drain();
        let mut accepted = 0usize;
        let mut duplicates = 0usize;
        let mut last_collected_at = String::new();

        for event in batch {
            let collected_at = (self.clock)();
            last_collected_at.clone_from(&collected_at);
            if self.is_duplicate(&event) {
                duplicates += 1;
                self.duplicate_event_ids
                    .push(event.event_id.as_str().to_string());
                self.diagnostics.push(
                    Diagnostic::warning(
                        DiagnosticCode::new(DiagnosticCategory::Conformance, 12),
                        format!(
                            "duplicate event id `{}` in execution `{}` ignored \
                             (idempotent handling)",
                            event.event_id, event.execution_id
                        ),
                    )
                    .element_ref(format!("event:{}", event.event_id.as_str()))
                    .remediation(
                        "emit each runtime event once, or rely on the documented \
                         idempotent de-duplication",
                    )
                    .build(),
                );
                continue;
            }

            self.next_arrival_seq += 1;
            self.collected.push(CollectedEvent {
                event,
                collected_at,
                arrival_seq: self.next_arrival_seq,
            });
            accepted += 1;
        }

        CollectionBatch {
            accepted,
            duplicates,
            collected_at: last_collected_at,
        }
    }

    /// Collect a single event directly (used by the ToolCallCollector write path).
    ///
    /// Applies the same idempotent de-duplication by `(execution_id, event_id)` as
    /// [`collect`]. Returns `true` if the event was accepted, `false` if it was a
    /// duplicate that was ignored.
    pub fn collect_one(&mut self, event: RuntimeEvent) -> bool {
        let collected_at = (self.clock)();
        if self.is_duplicate(&event) {
            self.duplicate_event_ids
                .push(event.event_id.as_str().to_string());
            self.diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, 12),
                    format!(
                        "duplicate event id `{}` in execution `{}` ignored \
                         (idempotent handling)",
                        event.event_id, event.execution_id
                    ),
                )
                .element_ref(format!("event:{}", event.event_id.as_str()))
                .remediation(
                    "emit each runtime event once, or rely on the documented \
                     idempotent de-duplication",
                )
                .build(),
            );
            return false;
        }

        self.next_arrival_seq += 1;
        self.collected.push(CollectedEvent {
            event,
            collected_at,
            arrival_seq: self.next_arrival_seq,
        });
        true
    }

    /// Collected events (after de-duplication, in arrival order).
    pub fn collected(&self) -> &[CollectedEvent] {
        &self.collected
    }

    /// Collection-layer diagnostics (idempotent duplicate ids).
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Duplicate event ids ignored idempotently.
    pub fn duplicate_event_ids(&self) -> &[String] {
        &self.duplicate_event_ids
    }

    /// Take the collected results.
    pub fn into_collected(self) -> Vec<CollectedEvent> {
        self.collected
    }

    fn is_duplicate(&self, event: &RuntimeEvent) -> bool {
        self.collected.iter().any(|existing| {
            existing.event.event_id == event.event_id
                && existing.event.execution_id == event.execution_id
        })
    }
}

/// One timeline entry (a row after sorting by occurrence time).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineEntry {
    /// Collection arrival sequence (preserves the original collection order).
    pub arrival_seq: u64,
    /// Event occurrence time (= `event.observed_at`).
    pub occurred_at: String,
    /// Collection time.
    pub collected_at: String,
    /// Offset seconds from the timeline start (earliest occurrence time); `None` when unparsable.
    pub offset_seconds: Option<i64>,
    /// Duration seconds from this event to the next (in occurrence order); `None` for the last entry or when unparsable.
    pub duration_seconds: Option<u64>,
    /// Whether it was late at collection: occurrence time earlier than the max occurrence time of already-collected events.
    pub late: bool,
    /// Lateness (seconds): how many seconds it was overtaken by a later-collected event.
    pub late_by_seconds: Option<u64>,
    /// Collection lag: `collected_at - occurred_at` (seconds); negative means the collection clock is earlier than the event clock.
    pub collection_lag_seconds: Option<i64>,
    /// The event body.
    pub event: RuntimeEvent,
}

impl TimelineEntry {
    /// Event kind.
    pub fn kind(&self) -> RuntimeEventKind {
        self.event.kind
    }

    /// Event identifier.
    pub fn event_id(&self) -> &str {
        self.event.event_id.as_str()
    }

    /// Target state of a state transition (`None` for non-transition events).
    pub fn target_state(&self) -> Option<&str> {
        self.event.target_state.as_ref().map(StableId::as_str)
    }
}

/// The timeline of one execution.
///
/// `conformance` is the verbatim result of the existing verdict (ABE-E5-01): this structure only adds
/// ordering, durations, and collection-side facts; it does **not** rewrite the verdict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionTimeline {
    /// Execution identifier.
    pub execution_id: String,
    /// Entries sorted by occurrence time.
    pub entries: Vec<TimelineEntry>,
    /// Occurrence-time span between the first and last event (seconds); `None` when there are no events.
    pub duration_seconds: Option<u64>,
    /// Whether all event occurrence times are parsable (a temporal order can be established).
    pub order_established: bool,
    /// Whether there is any out-of-order (including unparsable timestamps) — consistent with the `ABE-CONF-013` convention.
    pub out_of_order: bool,
    /// Number of late events.
    pub late_events: usize,
    /// Maximum collection lag (seconds, counting only non-negative values).
    pub max_collection_lag_seconds: Option<u64>,
    /// Existing conformance verdict (the `abe-conformance` ConformanceEngine).
    pub conformance: ConformanceReport,
    /// Collection-layer diagnostics (idempotent duplicate ids).
    pub collection_diagnostics: Vec<Diagnostic>,
    /// Trajectory source digest: canonical text of execution id + event id + arrival sequence + occurrence time + event kind;
    /// **does not include collection time**, so the same event input is reproducible across runs (event-set identity, QA-004).
    pub source_digest: Digest,
}

impl ExecutionTimeline {
    /// Conformance status (verbatim from the existing verdict).
    pub fn status(&self) -> ConformanceStatus {
        self.conformance.status
    }

    /// Violation records (verbatim from the existing verdict).
    pub fn violations(&self) -> &[Violation] {
        &self.conformance.violations
    }

    /// All diagnostics: collection layer + existing conformance verdict.
    pub fn diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        self.collection_diagnostics
            .iter()
            .chain(self.conformance.diagnostics.iter())
    }

    /// Whether a given diagnostic code is present.
    pub fn has_diagnostic(&self, category: DiagnosticCategory, number: u16) -> bool {
        self.diagnostics().any(|diagnostic| {
            diagnostic.code.category() == category && diagnostic.code.number() == number
        })
    }

    /// State transitions (in occurrence order).
    pub fn transitions(&self) -> impl Iterator<Item = &TimelineEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.kind() == RuntimeEventKind::StateTransition)
    }

    /// Tool calls (in occurrence order).
    pub fn tool_calls(&self) -> impl Iterator<Item = &TimelineEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.kind() == RuntimeEventKind::ToolCall)
    }
}

/// Reconstruct timelines (with the default judgement engine).
pub fn reconstruct_execution_timelines(
    contract: &RuntimeContract,
    collected: &[CollectedEvent],
    evidence: &[EvidenceEnvelope],
) -> Vec<ExecutionTimeline> {
    reconstruct_with_engine(&ConformanceEngine::new(), contract, collected, evidence)
}

/// Reconstruct timelines with the given judgement engine.
///
/// Events are grouped by `execution_id`; each group is judged independently into its own timeline. The judgement calls
/// [`ConformanceEngine::check`] — the same code path as `abe conformance`,
/// so the out-of-order / missing / clock-skew / forged-evidence conclusions cannot drift.
///
/// Convention note: evidence judgement applies to the **entire evidence set passed in** (same as `abe conformance`),
/// not filtered by `execution_id`. Hence multiple execution timelines share one evidence conclusion,
/// and it must not be read as "a single execution passed the evidence requirements on its own".
pub fn reconstruct_with_engine(
    engine: &ConformanceEngine,
    contract: &RuntimeContract,
    collected: &[CollectedEvent],
    evidence: &[EvidenceEnvelope],
) -> Vec<ExecutionTimeline> {
    rebuild(engine, contract, collected, evidence, None)
}

/// Reconstruct timelines, recomputing evidence integrity with the payload repository (`ABE-CONF-016`).
///
/// The only difference from [`reconstruct_with_engine`] is that the judgement goes through
/// [`ConformanceEngine::check_with_payloads`], so forged-evidence fixture
/// conclusions match `abe conformance --payload-root`.
pub fn reconstruct_with_engine_and_payloads(
    engine: &ConformanceEngine,
    contract: &RuntimeContract,
    collected: &[CollectedEvent],
    evidence: &[EvidenceEnvelope],
    payloads: &dyn PayloadRepository,
) -> Vec<ExecutionTimeline> {
    rebuild(engine, contract, collected, evidence, Some(payloads))
}

fn rebuild(
    engine: &ConformanceEngine,
    contract: &RuntimeContract,
    collected: &[CollectedEvent],
    evidence: &[EvidenceEnvelope],
    payloads: Option<&dyn PayloadRepository>,
) -> Vec<ExecutionTimeline> {
    let mut groups: Vec<(String, Vec<CollectedEvent>)> = Vec::new();
    for item in collected {
        let execution_id = item.event.execution_id.as_str().to_string();
        match groups
            .iter_mut()
            .find(|(existing, _)| existing == &execution_id)
        {
            Some((_, events)) => events.push(item.clone()),
            None => groups.push((execution_id, vec![item.clone()])),
        }
    }

    groups
        .into_iter()
        .map(|(execution_id, mut events)| {
            events.sort_by_key(|event| event.arrival_seq);
            let mut collection_diagnostics = Vec::new();
            let events = deduplicate(&execution_id, events, &mut collection_diagnostics);
            build_timeline(
                engine,
                contract,
                &execution_id,
                &events,
                evidence,
                payloads,
                collection_diagnostics,
            )
        })
        .collect()
}

/// De-duplicate idempotently by `event_id` (defensive: callers other than the Collector may construct trajectories directly).
fn deduplicate(
    execution_id: &str,
    events: Vec<CollectedEvent>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<CollectedEvent> {
    let mut seen: Vec<String> = Vec::new();
    let mut unique = Vec::with_capacity(events.len());
    for item in events {
        let id = item.event.event_id.as_str().to_string();
        if seen.contains(&id) {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, 12),
                    format!(
                        "duplicate event id `{id}` in execution `{execution_id}` ignored \
                         (idempotent handling)"
                    ),
                )
                .element_ref(format!("event:{id}"))
                .remediation("emit each runtime event once")
                .build(),
            );
            continue;
        }
        seen.push(id);
        unique.push(item);
    }
    unique
}

fn build_timeline(
    engine: &ConformanceEngine,
    contract: &RuntimeContract,
    execution_id: &str,
    collected: &[CollectedEvent],
    evidence: &[EvidenceEnvelope],
    payloads: Option<&dyn PayloadRepository>,
    collection_diagnostics: Vec<Diagnostic>,
) -> ExecutionTimeline {
    // Existing verdict: feed the engine in collection (declaration) order, so the "declaration order vs occurrence time" out-of-order judgement is reproduced.
    let raw_events: Vec<RuntimeEvent> = collected.iter().map(|item| item.event.clone()).collect();
    let conformance = match payloads {
        Some(payloads) => engine.check_with_payloads(contract, &raw_events, evidence, payloads),
        None => engine.check(contract, &raw_events, evidence),
    };

    // Arrival-order view: lateness judgement and collection lag.
    let mut arrival_order: Vec<&CollectedEvent> = collected.iter().collect();
    arrival_order.sort_by_key(|item| item.arrival_seq);

    let mut max_occurred: Option<i64> = None;
    let mut late: BTreeMap<u64, (bool, Option<u64>)> = BTreeMap::new();
    let mut max_collection_lag: Option<u64> = None;
    for item in &arrival_order {
        let occurred = timeline::parse_rfc3339_utc(&item.event.observed_at);
        let lag = timeline::parse_rfc3339_utc(&item.collected_at)
            .zip(occurred)
            .map(|(collected, occurred)| collected - occurred);
        if let Some(lag) = lag {
            if lag > 0 {
                max_collection_lag = Some(
                    max_collection_lag.map_or(u64::try_from(lag).unwrap_or(u64::MAX), |current| {
                        current.max(u64::try_from(lag).unwrap_or(u64::MAX))
                    }),
                );
            }
        }
        let (is_late, late_by) = match (occurred, max_occurred) {
            (Some(occurred), Some(maximum)) if occurred < maximum => (
                true,
                Some(u64::try_from(maximum - occurred).unwrap_or(u64::MAX)),
            ),
            (Some(occurred), _) => {
                max_occurred = Some(maximum_or(occurred, max_occurred));
                (false, None)
            }
            (None, _) => (false, None),
        };
        late.insert(item.arrival_seq, (is_late, late_by));
    }

    // Occurrence-time view: sorting (unparsable events go last, keeping arrival order).
    let mut sorted: Vec<&CollectedEvent> = collected.iter().collect();
    sorted.sort_by_key(|item| {
        let occurred = timeline::parse_rfc3339_utc(&item.event.observed_at);
        (
            occurred.is_none(),
            occurred.unwrap_or(i64::MIN),
            item.arrival_seq,
        )
    });

    let parsed: Vec<Option<i64>> = sorted
        .iter()
        .map(|item| timeline::parse_rfc3339_utc(&item.event.observed_at))
        .collect();
    let base = parsed.iter().flatten().copied().min();

    let mut entries: Vec<TimelineEntry> = Vec::with_capacity(sorted.len());
    for (index, item) in sorted.iter().enumerate() {
        let occurred = parsed[index];
        let next = parsed.get(index + 1).copied().flatten();
        let duration_seconds = occurred.zip(next).and_then(|(current, next)| {
            u64::try_from(next - current)
                .ok()
                .filter(|_| next >= current)
        });
        let (is_late, late_by) = late
            .get(&item.arrival_seq)
            .copied()
            .unwrap_or((false, None));
        let collection_lag_seconds = timeline::parse_rfc3339_utc(&item.collected_at)
            .zip(occurred)
            .map(|(collected, occurred)| collected - occurred);
        entries.push(TimelineEntry {
            arrival_seq: item.arrival_seq,
            occurred_at: item.event.observed_at.clone(),
            collected_at: item.collected_at.clone(),
            offset_seconds: occurred.zip(base).map(|(occurred, base)| occurred - base),
            duration_seconds,
            late: is_late,
            late_by_seconds: late_by,
            collection_lag_seconds,
            event: item.event.clone(),
        });
    }

    let duration_seconds = match base {
        Some(base) => parsed
            .iter()
            .flatten()
            .map(|occurred| occurred - base)
            .max()
            .and_then(|span| u64::try_from(span).ok()),
        None => None,
    };
    let order_established = parsed.iter().all(Option::is_some);
    let late_events = entries.iter().filter(|entry| entry.late).count();
    let out_of_order = late_events > 0
        || conformance.diagnostics.iter().any(|diagnostic| {
            diagnostic.code.category() == DiagnosticCategory::Conformance
                && diagnostic.code.number() == 13
        });

    let source_digest = source_digest(execution_id, &arrival_order);

    ExecutionTimeline {
        execution_id: execution_id.to_string(),
        entries,
        duration_seconds,
        order_established,
        out_of_order,
        late_events,
        max_collection_lag_seconds: max_collection_lag,
        conformance,
        collection_diagnostics,
        source_digest,
    }
}

fn maximum_or(candidate: i64, current: Option<i64>) -> i64 {
    current.map_or(candidate, |current| current.max(candidate))
}

/// Trajectory identity digest: canonical text of execution id + event id + arrival sequence + occurrence time + event kind.
///
/// View artifacts carry this digest, so the "which trajectory does this view correspond to" check can be done later.
///
/// **Excludes collection time** (`collected_at`): collection time is the wall clock of each run, and including it would give
/// the same event different digests across runs, so the digest could not serve as a cross-run "view ↔ trajectory" identity
/// (QA-004). Digest convention = event-set identity (including arrival sequence): the same event input (same arrival sequence)
/// yields the same digest in any run; a different arrival sequence is a different trajectory, and the digest changes with it.
fn source_digest(execution_id: &str, arrival_order: &[&CollectedEvent]) -> Digest {
    let mut canonical = String::new();
    for item in arrival_order {
        canonical.push_str(&format!(
            "{execution_id}\t{}\t{}\t{}\t{}\n",
            item.event.event_id,
            item.arrival_seq,
            item.event.observed_at,
            item.event.kind.as_str(),
        ));
    }
    Digest::of_str(&canonical)
}

//! Hermes Agent Runtime adapter — the real third-party runtime path.
//!
//! Issue #113 (`ABE-TD-001`, `ABE-TD-002`, `ABE-TD-003`, `ABE-TD-004`) is the
//! only unclosed P0 of REV-019: ABE had **no** end-to-end evidence from a
//! real third-party agent runtime. This crate closes the technical half of
//! that gap: it consumes the **live** `stream-json` event stream of the Hermes
//! Agent runtime and produces ABE runtime events and evidence envelopes from it.
//!
//! # What "real" means here
//!
//! The events are not synthesized. They come from a real `hermes` process,
//! and the `session_id` / `tool_call_id` values in the produced evidence are
//! the ones the runtime actually reported. The adapter never fabricates a
//! tool call, never rewrites a tool call id, and never re-stamps an event's
//! producer — it binds its own identity (`rt:hermes`) to the events it
//! originates, exactly like the `ToolCallCollector` does for the reference
//! runtime.
//!
//! # Recovery (`ABE-TD-003`)
//!
//! A collector can die while the runtime keeps working. The adapter therefore
//! separates **ingestion** from **process lifetime**:
//!
//! - [`HermesIngestState`] is the durable state: what the adapter remembers
//!   about the tool calls it has already ingested, plus the execution's event
//!   sequence counter. It is serializable, so it can be written to disk.
//! - [`HermesAdapter::ingest`] consumes one captured segment against that
//!   state and returns only what is **new**.
//! - [`HermesRecovery`] drives a whole capture across restarts.
//!   [`HermesRecovery::restore`] starts a *fresh* recovery from a persisted
//!   state — that is what a collector restart looks like from the outside.
//!
//! Three properties follow, and each is asserted by a test:
//!
//! 1. **No duplicate execution.** A tool call that was already ingested is
//!    never dispatched twice and never produces a second event; it is
//!    reported in [`HermesIngestOutcome::duplicates`].
//! 2. **No lost terminal event.** When the dispatch was observed before the
//!    restart and the result arrives after it, the terminal event is still
//!    emitted — the fresh collector has no pending call, so the adapter emits
//!    the event directly instead of dropping the result.
//! 3. **One sequence across restarts.** The collector's counter restarts with
//!    every process; the adapter owns the execution's sequence, so the event
//!    stream stays strictly increasing and duplicate-free across a restart.
//!
//! # Trust boundary (read before using the evidence)
//!
//! - The `producer` of a produced envelope is the **origin of the payload**
//!   (`hermes-terminal-tool`, `hermes-agent`, `hermes-runtime`) — see
//!   `integrations/hermes/README.md` §4.
//! - The optional signature is applied by **this adapter** with its own key.
//!   It attests *"the adapter observed this payload"*, **not** *"the runtime
//!   signed it"*. The signature says nothing about Hermes' own identity.
//! - `behavior_element_refs` is left **empty**. Hermes has no contract state
//!   machine and its events carry no IR references, so the adapter must not
//!   invent them. An empty reference list is what makes the conformance
//!   verdict `PARTIAL` — see `ABE-TD-004`'s scope limit.
//! - A **failed** tool call is not proof that nothing happened. The runtime
//!   reports the failure, and the adapter records the failure together with
//!   the exit code the runtime reported — it never upgrades a failed call to
//!   a success, and it never discards the output the runtime really produced.
//! - The collector does **not** stamp a system clock on the events it
//!   writes. Every `observed_at` comes from the **Hermes** event's own
//!   timestamp, and the collector only names the clock it can actually
//!   attribute: the session-completion event carries
//!   `clock_source = "hermes"`, while the tool-call events the adapter
//!   constructs leave `clock_source` unset rather than claim a clock they
//!   cannot attribute (see the collector's `clock_source` contract in
//!   `abe-conformance`). The sub-second precision of the runtime's own
//!   millisecond timestamps is dropped (the repository's RFC 3339 helpers
//!   are second-precision); ordering is carried by `seq`, not by the
//!   timestamp.
//!
//! **Where this lives, and why.** ABE-ENG-001 §5 freezes the workspace at
//! **22 crates**, and that set contains no slot for a third-party runtime
//! adapter implementation — the `integrations/` directories hold contracts
//! and samples only (`integrations/hermes/README.md`: "本目录不含接入实现
//! 代码"). Adding a 23rd crate would change a normative, published
//! specification and therefore needs an ADR plus an ABE-ENG-001 R1.1
//! revision, not a patch. The adapter therefore sits in the **CLI layer**
//! (`abe-cli`, L7), which already depends on `abe-model` (process
//! supervision), `abe-conformance`, `abe-evidence` and `abe-contract`, and
//! which changes no frozen constant. Promoting the adapter to a dedicated L4
//! backend crate is registered as a follow-up in the remediation plan
//! (ABE-TD-001's architectural follow-up).

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use abe_conformance::collector::ToolCallCollector;
use abe_conformance::events::{RuntimeEvent, RuntimeEventKind};
use abe_conformance::timeline::format_rfc3339_utc;
use abe_core::{Digest, StableId};
use abe_evidence::ed25519_dalek::SigningKey;
use abe_evidence::{sign_envelope, EvidenceEnvelope, EvidenceType, ProducerKind, TrustLevel};
use serde::{Deserialize, Serialize};

/// The producer identity this adapter binds to the events it originates.
pub const HERMES_PRODUCER: &str = "rt:hermes";

/// Producer of a tool artifact (`integrations/hermes/README.md` §4).
pub const HERMES_TOOL_PRODUCER: &str = "hermes-terminal-tool";

/// Producer of the agent's final message.
pub const HERMES_AGENT_PRODUCER: &str = "hermes-agent";

/// Producer of the runtime's own observation of the session.
pub const HERMES_RUNTIME_PRODUCER: &str = "hermes-runtime";

/// The `hermes` binary name looked up on `PATH`.
pub const HERMES_PROGRAM: &str = "hermes";

/// Adapter failures.
///
/// Every variant is a *fail-closed* condition: the adapter refuses to produce
/// a partial execution that looks complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HermesError {
    /// A line of the stream was not valid JSON.
    MalformedStream {
        /// 1-based line number.
        line: usize,
        /// Parser detail.
        detail: String,
    },
    /// A runtime-supplied identifier is not a valid ABE `StableId`.
    InvalidIdentifier {
        /// The offending value.
        value: String,
        /// Why it was rejected.
        detail: String,
    },
    /// The runtime process could not be started, or reported a hard failure.
    Runtime {
        /// What went wrong.
        detail: String,
    },
}

impl std::fmt::Display for HermesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HermesError::MalformedStream { line, detail } => {
                write!(f, "hermes stream line {line} is not valid JSON: {detail}")
            }
            HermesError::InvalidIdentifier { value, detail } => {
                write!(
                    f,
                    "hermes identifier {value:?} is not a valid StableId: {detail}"
                )
            }
            HermesError::Runtime { detail } => write!(f, "hermes runtime failure: {detail}"),
        }
    }
}

impl std::error::Error for HermesError {}

/// One event of the Hermes `stream-json` protocol.
#[derive(Clone, Debug, PartialEq)]
pub enum HermesEvent {
    /// Session initialisation.
    Init {
        /// The model the runtime selected, when it reports one.
        model: Option<String>,
        /// Runtime timestamp (unix milliseconds).
        timestamp: i64,
    },
    /// A tool call was dispatched.
    ToolUse {
        /// The tool's name (for example `terminal`).
        name: String,
        /// The runtime's stable tool call identifier.
        tool_call_id: String,
        /// The tool input, verbatim.
        input: serde_json::Value,
        /// Runtime timestamp (unix milliseconds).
        timestamp: i64,
    },
    /// A tool call produced a result.
    ToolResult {
        /// The tool's name.
        name: String,
        /// The tool call this result belongs to.
        tool_call_id: String,
        /// The tool's output, verbatim.
        output: String,
        /// Whether the runtime flagged the result as an error.
        is_error: bool,
        /// How long the tool took, when reported.
        duration_ms: Option<i64>,
        /// Runtime timestamp (unix milliseconds).
        timestamp: i64,
    },
    /// A fragment of the agent's answer.
    Text {
        /// The fragment, verbatim.
        text: String,
        /// Runtime timestamp (unix milliseconds).
        timestamp: i64,
    },
    /// The session finished.
    Completed {
        /// The runtime's session identifier.
        session_id: Option<String>,
        /// The process exit code, when reported.
        exit_code: Option<i32>,
        /// The agent's final message.
        text: Option<String>,
        /// Total session duration, when reported.
        duration_ms: Option<i64>,
        /// Runtime timestamp (unix milliseconds).
        timestamp: i64,
    },
    /// An event type this adapter does not model.
    ///
    /// It is **counted**, never silently dropped: an unmodelled event type
    /// means the adapter may be missing observations.
    Unrecognized {
        /// The raw `type` discriminator.
        event_type: String,
        /// Runtime timestamp (unix milliseconds), when present.
        timestamp: Option<i64>,
    },
}

#[derive(Deserialize)]
struct WireSystem {
    #[serde(default)]
    model: Option<String>,
}

#[derive(Deserialize)]
struct WireToolUse {
    name: String,
    tool_call_id: String,
    #[serde(default)]
    input: serde_json::Value,
}

#[derive(Deserialize)]
struct WireToolResult {
    name: String,
    tool_call_id: String,
    output: String,
    #[serde(default)]
    duration_ms: Option<i64>,
    #[serde(default)]
    is_error: bool,
}

#[derive(Deserialize)]
struct WireText {
    text: String,
}

#[derive(Deserialize)]
struct WireResult {
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    exit_code: Option<i32>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    duration_ms: Option<i64>,
}

/// Parse a `stream-json` capture into typed events.
///
/// The parser is **strict**: a line that is not valid JSON is an error, not a
/// skipped line. Silently skipping a line would mean silently dropping an
/// observation, which is exactly what this stage must not do.
pub fn parse_stream(raw: &str) -> Result<Vec<HermesEvent>, HermesError> {
    let mut events = Vec::new();
    for (index, line) in raw.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: serde_json::Value =
            serde_json::from_str(line).map_err(|error| HermesError::MalformedStream {
                line: index + 1,
                detail: error.to_string(),
            })?;
        let event_type = value
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let timestamp = value.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0);

        let event = match event_type.as_str() {
            "system" => {
                let wire: WireSystem = serde_json::from_value(value).map_err(|error| {
                    HermesError::MalformedStream {
                        line: index + 1,
                        detail: error.to_string(),
                    }
                })?;
                HermesEvent::Init {
                    model: wire.model,
                    timestamp,
                }
            }
            "tool_use" => {
                let wire: WireToolUse = serde_json::from_value(value).map_err(|error| {
                    HermesError::MalformedStream {
                        line: index + 1,
                        detail: error.to_string(),
                    }
                })?;
                HermesEvent::ToolUse {
                    name: wire.name,
                    tool_call_id: wire.tool_call_id,
                    input: wire.input,
                    timestamp,
                }
            }
            "tool_result" => {
                let wire: WireToolResult = serde_json::from_value(value).map_err(|error| {
                    HermesError::MalformedStream {
                        line: index + 1,
                        detail: error.to_string(),
                    }
                })?;
                HermesEvent::ToolResult {
                    name: wire.name,
                    tool_call_id: wire.tool_call_id,
                    output: wire.output,
                    is_error: wire.is_error,
                    duration_ms: wire.duration_ms,
                    timestamp,
                }
            }
            "text" => {
                let wire: WireText = serde_json::from_value(value).map_err(|error| {
                    HermesError::MalformedStream {
                        line: index + 1,
                        detail: error.to_string(),
                    }
                })?;
                HermesEvent::Text {
                    text: wire.text,
                    timestamp,
                }
            }
            "result" => {
                let wire: WireResult = serde_json::from_value(value).map_err(|error| {
                    HermesError::MalformedStream {
                        line: index + 1,
                        detail: error.to_string(),
                    }
                })?;
                HermesEvent::Completed {
                    session_id: wire.session_id.filter(|s| !s.is_empty()),
                    exit_code: wire.exit_code,
                    text: wire.text,
                    duration_ms: wire.duration_ms,
                    timestamp,
                }
            }
            other => HermesEvent::Unrecognized {
                event_type: other.to_string(),
                timestamp: Some(timestamp),
            },
        };
        events.push(event);
    }
    Ok(events)
}

/// The outcome of a tool call, as the runtime reported it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCallOutcome {
    /// The call was dispatched; its result has not been observed yet.
    Begun,
    /// The tool reported success.
    Completed,
    /// The tool reported a failure.
    ///
    /// A failure is **not** proof that nothing happened: the external side
    /// effect may have been applied before the failure was reported.
    Failed {
        /// The exit code the runtime reported, when it reported one.
        exit_code: Option<i32>,
    },
}

/// What the adapter durably remembers about one tool call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HermesToolCallState {
    /// The outcome so far.
    pub outcome: ToolCallOutcome,
    /// The tool's name.
    pub tool: String,
    /// The ABE action identity the call is bound to.
    pub action_id: String,
}

/// The adapter's durable ingestion state — what survives a collector restart.
///
/// It is serializable so that a collector can persist it and a restarted
/// collector can resume from it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HermesIngestState {
    /// The execution this state belongs to.
    pub execution_id: String,
    /// The tool calls already ingested, keyed by the runtime's tool call id.
    pub tool_calls: BTreeMap<String, HermesToolCallState>,
    /// The next sequence number this execution's event stream will use.
    pub next_seq: u64,
    /// How many stream events have been ingested.
    pub ingested_events: usize,
    /// Whether the session reported completion.
    pub completed: bool,
    /// The runtime's session id, once it is known.
    pub session_id: Option<String>,
}

impl HermesIngestState {
    /// A fresh state for a new execution.
    pub fn new(execution_id: impl Into<String>) -> Self {
        Self {
            execution_id: execution_id.into(),
            tool_calls: BTreeMap::new(),
            next_seq: 0,
            ingested_events: 0,
            completed: false,
            session_id: None,
        }
    }
}

/// A tool call observed in the real runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HermesToolCall {
    /// The runtime's tool call identifier.
    pub tool_call_id: String,
    /// The tool's name.
    pub tool: String,
    /// The ABE action identity the tool call is bound to.
    pub action_id: String,
    /// Whether the tool reported success.
    pub succeeded: bool,
    /// The exit code the runtime reported, when it reported one.
    pub exit_code: Option<i32>,
    /// How long the tool took, when reported.
    pub duration_ms: Option<i64>,
}

/// What one ingest pass produced.
#[derive(Clone, Debug)]
pub struct HermesIngestOutcome {
    /// The new durable state.
    pub state: HermesIngestState,
    /// The **new** runtime events of this pass.
    pub events: Vec<RuntimeEvent>,
    /// The evidence envelopes produced by this pass.
    pub evidence: Vec<EvidenceEnvelope>,
    /// The payload bytes behind the evidence, keyed by `payload_ref`.
    pub payloads: BTreeMap<String, Vec<u8>>,
    /// The tool calls observed in this pass.
    pub tool_calls: Vec<HermesToolCall>,
    /// Tool calls that had already been ingested and were therefore skipped.
    pub duplicates: Vec<String>,
    /// Tool results whose dispatch was never observed.
    pub orphans: Vec<String>,
    /// The agent's final message, when the segment carried one.
    pub final_text: Option<String>,
    /// The process exit code the runtime reported.
    pub exit_code: Option<i32>,
    /// How many event types the adapter did not model.
    pub unrecognized_events: usize,
}

/// The result of mapping a real runtime execution.
#[derive(Clone, Debug)]
pub struct HermesExecution {
    /// The ABE execution identity (`exec:hermes-<session id>`).
    pub execution_id: StableId,
    /// The runtime's session identifier, when the session completed.
    pub session_id: Option<String>,
    /// The runtime events, in the order the runtime reported them.
    pub events: Vec<RuntimeEvent>,
    /// The evidence envelopes wrapping the runtime's outputs.
    pub evidence: Vec<EvidenceEnvelope>,
    /// The payload bytes behind each evidence envelope, keyed by `payload_ref`.
    pub payloads: BTreeMap<String, Vec<u8>>,
    /// The tool calls observed.
    pub tool_calls: Vec<HermesToolCall>,
    /// The agent's final message.
    pub final_text: Option<String>,
    /// The process exit code, when reported.
    pub exit_code: Option<i32>,
    /// Whether the session reported completion.
    pub completed: bool,
    /// How many event types the adapter did not model.
    pub unrecognized_events: usize,
    /// The durable state after the last ingest.
    pub state: HermesIngestState,
    /// Tool calls that had already been ingested and were therefore skipped.
    pub duplicates: Vec<String>,
    /// Tool results whose dispatch was never observed.
    pub orphans: Vec<String>,
}

/// Maps a real Hermes execution onto ABE runtime events and evidence.
#[derive(Clone, Debug)]
pub struct HermesAdapter {
    producer: StableId,
    signer: Option<SigningKey>,
    key_id: String,
    key_version: u64,
}

impl Default for HermesAdapter {
    fn default() -> Self {
        Self {
            producer: StableId::new(HERMES_PRODUCER).expect("the producer id is a valid StableId"),
            signer: None,
            key_id: String::new(),
            key_version: 0,
        }
    }
}

impl HermesAdapter {
    /// A new adapter with no signing identity.
    pub fn new() -> Self {
        Self::default()
    }

    /// Bind a different producer identity to the originated events.
    pub fn with_producer(mut self, producer: StableId) -> Self {
        self.producer = producer;
        self
    }

    /// Sign the produced envelopes with the adapter's own key.
    ///
    /// The signature attests that *the adapter* observed the payload. It does
    /// not attest the runtime's identity — see the module documentation.
    pub fn with_signer(
        mut self,
        signing: SigningKey,
        key_id: impl Into<String>,
        key_version: u64,
    ) -> Self {
        self.signer = Some(signing);
        self.key_id = key_id.into();
        self.key_version = key_version;
        self
    }

    /// Map a captured `stream-json` execution in one pass.
    pub fn map_stream(&self, raw: &str) -> Result<HermesExecution, HermesError> {
        let events = parse_stream(raw)?;

        let session_id = events.iter().find_map(|event| match event {
            HermesEvent::Completed { session_id, .. } => {
                session_id.clone().filter(|value| !value.is_empty())
            }
            _ => None,
        });

        let execution_id = match &session_id {
            Some(session) => stable_id(&format!("exec:hermes-{session}"))?,
            // A session that never completed (a crash, a killed process) still
            // has to be identifiable. The digest of the captured stream keeps
            // the id stable and content-bound.
            None => {
                let digest = Digest::of_bytes(raw.as_bytes());
                stable_id(&format!("exec:hermes-partial-{}", &digest.as_str()[..16]))?
            }
        };

        let mut state = HermesIngestState::new(execution_id.as_str());
        state.session_id = session_id.clone();
        let outcome = self.ingest(&state, raw)?;
        Ok(HermesExecution {
            execution_id,
            session_id,
            events: outcome.events,
            evidence: outcome.evidence,
            payloads: outcome.payloads,
            tool_calls: outcome.tool_calls,
            final_text: outcome.final_text,
            exit_code: outcome.exit_code,
            completed: outcome.state.completed,
            unrecognized_events: outcome.unrecognized_events,
            state: outcome.state,
            duplicates: outcome.duplicates,
            orphans: outcome.orphans,
        })
    }

    /// Ingest one captured segment, continuing from a durable state.
    ///
    /// This is the recovery entry point. The state carries everything the
    /// adapter already knows; the segment may repeat an already ingested
    /// tool call (a re-delivered prefix), and such a call is reported as a
    /// duplicate instead of being dispatched a second time.
    pub fn ingest(
        &self,
        state: &HermesIngestState,
        segment: &str,
    ) -> Result<HermesIngestOutcome, HermesError> {
        let parsed = parse_stream(segment)?;
        let mut state = state.clone();
        let execution_id = stable_id(&state.execution_id)?;

        let mut collector = ToolCallCollector::new().with_producer(self.producer.clone());
        let mut evidence: Vec<EvidenceEnvelope> = Vec::new();
        let mut payloads: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut tool_calls: Vec<HermesToolCall> = Vec::new();
        let mut duplicates: Vec<String> = Vec::new();
        let mut orphans: Vec<String> = Vec::new();
        let mut begun_here: HashSet<String> = HashSet::new();
        let mut text_buffer = String::new();
        let mut final_text = None;
        let mut exit_code = None;
        let mut unrecognized_events = 0usize;

        for event in &parsed {
            match event {
                HermesEvent::Init { .. } => {}
                HermesEvent::ToolUse {
                    name,
                    tool_call_id,
                    timestamp,
                    ..
                } => {
                    state.ingested_events += 1;
                    if state.tool_calls.contains_key(tool_call_id) {
                        // The dispatch was already ingested: a restarted
                        // collector must not emit a second begin for it.
                        duplicates.push(tool_call_id.clone());
                        continue;
                    }
                    let tool_call = stable_id(tool_call_id)?;
                    let action = stable_id(&format!("hermes:{name}"))?;
                    collector.begin_tool_call(
                        execution_id.clone(),
                        tool_call,
                        Some(action.clone()),
                        timestamp_rfc3339(*timestamp),
                        timestamp_rfc3339(*timestamp),
                    );
                    begun_here.insert(tool_call_id.clone());
                    state.tool_calls.insert(
                        tool_call_id.clone(),
                        HermesToolCallState {
                            outcome: ToolCallOutcome::Begun,
                            tool: name.clone(),
                            action_id: action.as_str().to_string(),
                        },
                    );
                }
                HermesEvent::ToolResult {
                    name,
                    tool_call_id,
                    output,
                    is_error,
                    duration_ms,
                    timestamp,
                } => {
                    state.ingested_events += 1;
                    let observed_at = timestamp_rfc3339(*timestamp);
                    let reported_exit_code = tool_exit_code(output);

                    match state
                        .tool_calls
                        .get(tool_call_id)
                        .map(|entry| entry.outcome)
                    {
                        Some(outcome) if !matches!(outcome, ToolCallOutcome::Begun) => {
                            // The result was already ingested.
                            duplicates.push(tool_call_id.clone());
                            continue;
                        }
                        Some(_) => {
                            // The dispatch is known. When it was dispatched in
                            // THIS process the collector completes it; when it
                            // was dispatched before the restart, the fresh
                            // collector has no pending call — so the terminal
                            // event is emitted directly rather than dropped.
                            let action_id = state
                                .tool_calls
                                .get(tool_call_id)
                                .map(|entry| entry.action_id.clone())
                                .unwrap_or_else(|| format!("hermes:{name}"));
                            if begun_here.contains(tool_call_id) {
                                let tool_call = stable_id(tool_call_id)?;
                                if *is_error {
                                    collector.fail_tool_call(
                                        execution_id.clone(),
                                        tool_call,
                                        output,
                                        observed_at.clone(),
                                        observed_at.clone(),
                                    );
                                } else {
                                    collector.complete_tool_call(
                                        execution_id.clone(),
                                        tool_call,
                                        observed_at.clone(),
                                        observed_at.clone(),
                                    );
                                }
                            } else {
                                let tool_call = stable_id(tool_call_id)?;
                                let action = stable_id(&action_id)?;
                                let event = if *is_error {
                                    RuntimeEvent {
                                        event_id: stable_id(&format!("{tool_call_id}.failed"))?,
                                        seq: 0,
                                        kind: RuntimeEventKind::ToolCall,
                                        execution_id: execution_id.clone(),
                                        attempt_id: None,
                                        tool_call_id: Some(tool_call),
                                        event_time: observed_at.clone(),
                                        observed_at: observed_at.clone(),
                                        persisted_at: None,
                                        clock_source: None,
                                        behavior_element_refs: vec![format!("error:{output}")],
                                        source_state: None,
                                        target_state: None,
                                        action_id: Some(action),
                                        producer: Some(self.producer.clone()),
                                    }
                                } else {
                                    RuntimeEvent {
                                        event_id: stable_id(&format!("{tool_call_id}.completed"))?,
                                        seq: 0,
                                        kind: RuntimeEventKind::ToolCall,
                                        execution_id: execution_id.clone(),
                                        attempt_id: None,
                                        tool_call_id: Some(tool_call),
                                        event_time: observed_at.clone(),
                                        observed_at: observed_at.clone(),
                                        persisted_at: None,
                                        clock_source: None,
                                        behavior_element_refs: Vec::new(),
                                        source_state: None,
                                        target_state: None,
                                        action_id: Some(action),
                                        producer: Some(self.producer.clone()),
                                    }
                                };
                                let mut source = vec![event];
                                collector.collect_from_source(&mut source);
                            }
                            if let Some(entry) = state.tool_calls.get_mut(tool_call_id) {
                                entry.outcome = if *is_error {
                                    ToolCallOutcome::Failed {
                                        exit_code: reported_exit_code,
                                    }
                                } else {
                                    ToolCallOutcome::Completed
                                };
                            }
                        }
                        None => {
                            // An orphan result: the runtime produced output for
                            // a dispatch that was never observed. The payload
                            // is real, so it becomes evidence — but no event
                            // claims a call that was never seen.
                            orphans.push(tool_call_id.clone());
                            state.tool_calls.insert(
                                tool_call_id.clone(),
                                HermesToolCallState {
                                    outcome: ToolCallOutcome::Failed {
                                        exit_code: reported_exit_code,
                                    },
                                    tool: name.clone(),
                                    action_id: format!("hermes:{name}"),
                                },
                            );
                        }
                    }

                    // `source_ref` is the semantic origin of the payload; `payload_ref`
                    // is where the payload bytes live. They are different
                    // locators, and the consumer re-computes the digest through
                    // the latter.
                    let source_ref = format!("tool://{tool_call_id}");
                    let payload_ref = format!("payload://hermes/tool/{tool_call_id}");
                    let mut envelope = EvidenceEnvelope::new(
                        stable_id(&format!("ev:hermes-{tool_call_id}"))?,
                        EvidenceType::ToolResult,
                        HERMES_TOOL_PRODUCER,
                        ProducerKind::Tool,
                        execution_id.clone(),
                        observed_at.clone(),
                        tool_call_id.clone(),
                        source_ref,
                        Digest::of_bytes(output.as_bytes()),
                    );
                    envelope.tool_call_id = Some(stable_id(tool_call_id)?);
                    envelope.payload_ref = payload_ref.clone();
                    envelope.trust_level = TrustLevel::SelfReported;
                    envelope.behavior_element_refs = Vec::new();

                    payloads.insert(payload_ref, output.as_bytes().to_vec());
                    evidence.push(envelope);
                    tool_calls.push(HermesToolCall {
                        tool_call_id: tool_call_id.clone(),
                        tool: name.clone(),
                        action_id: format!("hermes:{name}"),
                        succeeded: match reported_exit_code {
                            Some(code) if code != 0 => false,
                            _ => !*is_error,
                        },
                        exit_code: reported_exit_code,
                        duration_ms: *duration_ms,
                    });
                }
                HermesEvent::Text { text, .. } => {
                    text_buffer.push_str(text);
                }
                HermesEvent::Completed {
                    session_id,
                    text,
                    exit_code: code,
                    duration_ms,
                    timestamp,
                } => {
                    // A restarted collector must not re-emit an already-observed
                    // completion: the session finished once, and a re-delivered
                    // `result` line must not produce a second completion event.
                    if state.completed {
                        continue;
                    }
                    state.completed = true;
                    exit_code = *code;
                    if session_id.is_some() {
                        state.session_id = session_id.clone();
                    }
                    if let Some(text) = text {
                        final_text = Some(text.clone());
                    }
                    let observed_at = timestamp_rfc3339(*timestamp);

                    // The session's own observation, as seen by the runtime.
                    let source_ref = format!("runtime://{}/observation", execution_id.as_str());
                    let payload_ref = format!("payload://hermes/session/{}", execution_id.as_str());
                    let observation = serde_json::json!({
                        "session_id": session_id,
                        "exit_code": code,
                        "duration_ms": duration_ms,
                        "completed": true,
                    });
                    let observation_bytes = observation.to_string();
                    let mut envelope = EvidenceEnvelope::new(
                        stable_id(&format!(
                            "ev:hermes-session-{}",
                            &execution_id.as_str()[12..]
                        ))?,
                        EvidenceType::RuntimeObservation,
                        HERMES_RUNTIME_PRODUCER,
                        ProducerKind::Runtime,
                        execution_id.clone(),
                        observed_at.clone(),
                        format!("corr:hermes-{}", execution_id.as_str()),
                        source_ref,
                        Digest::of_bytes(observation_bytes.as_bytes()),
                    );
                    envelope.payload_ref = payload_ref.clone();
                    envelope.trust_level = TrustLevel::RuntimeObserved;
                    payloads.insert(payload_ref, observation_bytes.into_bytes());
                    evidence.push(envelope);

                    // The agent's final message is a self-report.
                    let answer = final_text.clone().unwrap_or_else(|| text_buffer.clone());
                    if !answer.is_empty() {
                        let source_ref = format!("agent://{}/final-message", execution_id.as_str());
                        let payload_ref =
                            format!("payload://hermes/agent/{}", execution_id.as_str());
                        let mut envelope = EvidenceEnvelope::new(
                            stable_id(&format!(
                                "ev:hermes-agent-{}",
                                &execution_id.as_str()[12..]
                            ))?,
                            EvidenceType::AgentSelfReport,
                            HERMES_AGENT_PRODUCER,
                            ProducerKind::Agent,
                            execution_id.clone(),
                            observed_at.clone(),
                            format!("corr:hermes-{}", execution_id.as_str()),
                            source_ref,
                            Digest::of_bytes(answer.as_bytes()),
                        );
                        envelope.payload_ref = payload_ref.clone();
                        envelope.trust_level = TrustLevel::SelfReported;
                        payloads.insert(payload_ref, answer.into_bytes());
                        evidence.push(envelope);
                    }

                    // The execution-completed event is an observation of another
                    // source, so it goes through the collector's drain path: the
                    // collector keeps the producer it arrives with.
                    let completed_event = RuntimeEvent {
                        event_id: stable_id(&format!(
                            "evt:hermes-completed-{}",
                            &execution_id.as_str()[12..]
                        ))?,
                        seq: 0,
                        kind: RuntimeEventKind::ExecutionCompleted,
                        execution_id: execution_id.clone(),
                        attempt_id: None,
                        tool_call_id: None,
                        event_time: observed_at.clone(),
                        observed_at,
                        persisted_at: None,
                        clock_source: Some("hermes".to_string()),
                        behavior_element_refs: Vec::new(),
                        source_state: None,
                        target_state: None,
                        action_id: None,
                        producer: Some(self.producer.clone()),
                    };
                    let mut source = vec![completed_event];
                    collector.collect_from_source(&mut source);
                }
                HermesEvent::Unrecognized { .. } => {
                    unrecognized_events += 1;
                }
            }
        }

        if let Some(signing) = &self.signer {
            for envelope in &mut evidence {
                sign_envelope(envelope, &self.key_id, self.key_version, signing).map_err(
                    |error| HermesError::Runtime {
                        detail: format!("cannot sign evidence envelope: {error:?}"),
                    },
                )?;
            }
        }

        // The collector's counter restarts with every process; the execution's
        // event sequence must not. Re-number the events this pass produced so
        // the stream stays strictly increasing and duplicate-free across a
        // restart.
        let mut events: Vec<RuntimeEvent> = Vec::new();
        for collected in collector.collected() {
            let mut event = collected.event.clone();
            event.seq = state.next_seq + events.len() as u64;
            events.push(event);
        }
        state.next_seq += events.len() as u64;

        // A restarted collector may report the same tool_call_id as a duplicate
        // both from its `tool_use` line and its `tool_result` line. Collapse
        // consecutive repeats so each already-ingested call is reported once.
        duplicates.dedup();

        Ok(HermesIngestOutcome {
            state,
            events,
            evidence,
            payloads,
            tool_calls,
            duplicates,
            orphans,
            final_text,
            exit_code,
            unrecognized_events,
        })
    }
}

/// Drives a Hermes capture across collector restarts.
///
/// [`HermesRecovery::restore`] is the restart: a **fresh** recovery that only
/// has the persisted state. Everything else (events, evidence, payloads) has
/// to be re-derived from the segments that are ingested after the restart,
/// which is exactly what a real collector can do.
#[derive(Clone, Debug)]
pub struct HermesRecovery {
    adapter: HermesAdapter,
    state: HermesIngestState,
    events: Vec<RuntimeEvent>,
    evidence: Vec<EvidenceEnvelope>,
    payloads: BTreeMap<String, Vec<u8>>,
    tool_calls: Vec<HermesToolCall>,
    duplicates: Vec<String>,
    orphans: Vec<String>,
    final_text: Option<String>,
    exit_code: Option<i32>,
    unrecognized_events: usize,
}

impl HermesRecovery {
    /// Start a recovery for a new execution.
    pub fn new(adapter: HermesAdapter, execution_id: impl Into<String>) -> Self {
        Self {
            adapter,
            state: HermesIngestState::new(execution_id),
            events: Vec::new(),
            evidence: Vec::new(),
            payloads: BTreeMap::new(),
            tool_calls: Vec::new(),
            duplicates: Vec::new(),
            orphans: Vec::new(),
            final_text: None,
            exit_code: None,
            unrecognized_events: 0,
        }
    }

    /// Restart: a fresh recovery that continues from a persisted state.
    pub fn restore(adapter: HermesAdapter, state: HermesIngestState) -> Self {
        Self {
            adapter,
            state,
            events: Vec::new(),
            evidence: Vec::new(),
            payloads: BTreeMap::new(),
            tool_calls: Vec::new(),
            duplicates: Vec::new(),
            orphans: Vec::new(),
            final_text: None,
            exit_code: None,
            unrecognized_events: 0,
        }
    }

    /// Ingest one captured segment.
    pub fn ingest_segment(&mut self, segment: &str) -> Result<(), HermesError> {
        let outcome = self.adapter.ingest(&self.state, segment)?;
        self.state = outcome.state;
        self.events.extend(outcome.events);
        self.evidence.extend(outcome.evidence);
        self.payloads.extend(outcome.payloads);
        self.tool_calls.extend(outcome.tool_calls);
        self.duplicates.extend(outcome.duplicates);
        self.orphans.extend(outcome.orphans);
        if outcome.final_text.is_some() {
            self.final_text = outcome.final_text;
        }
        if outcome.exit_code.is_some() {
            self.exit_code = outcome.exit_code;
        }
        self.unrecognized_events += outcome.unrecognized_events;
        Ok(())
    }

    /// The durable state, ready to be persisted.
    pub fn state(&self) -> &HermesIngestState {
        &self.state
    }

    /// The events observed so far.
    pub fn events(&self) -> &[RuntimeEvent] {
        &self.events
    }

    /// The evidence observed so far.
    pub fn evidence(&self) -> &[EvidenceEnvelope] {
        &self.evidence
    }

    /// The payloads behind the evidence.
    pub fn payloads(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.payloads
    }

    /// The tool calls observed so far.
    pub fn tool_calls(&self) -> &[HermesToolCall] {
        &self.tool_calls
    }

    /// The tool calls that were skipped because they had already been ingested.
    pub fn duplicates(&self) -> &[String] {
        &self.duplicates
    }

    /// The tool results whose dispatch was never observed.
    pub fn orphans(&self) -> &[String] {
        &self.orphans
    }

    /// The execution as a whole.
    pub fn execution(&self) -> HermesExecution {
        HermesExecution {
            execution_id: stable_id(&self.state.execution_id).unwrap_or_else(|_| {
                StableId::new("exec:hermes-unknown").expect("the fallback id is valid")
            }),
            session_id: self.state.session_id.clone(),
            events: self.events.clone(),
            evidence: self.evidence.clone(),
            payloads: self.payloads.clone(),
            tool_calls: self.tool_calls.clone(),
            final_text: self.final_text.clone(),
            exit_code: self.exit_code,
            completed: self.state.completed,
            unrecognized_events: self.unrecognized_events,
            state: self.state.clone(),
            duplicates: self.duplicates.clone(),
            orphans: self.orphans.clone(),
        }
    }
}

/// The outcome of running the real Hermes runtime.
#[derive(Clone, Debug)]
pub struct HermesRun {
    /// The raw `stream-json` capture (stdout).
    pub stream: String,
    /// The runtime's diagnostics (stderr).
    pub stderr: String,
    /// The process exit code, when the process was not killed.
    pub exit_code: Option<i32>,
    /// Whether the runtime was terminated by the timeout.
    pub timed_out: bool,
    /// Whether the capture was truncated.
    pub truncated: bool,
}

/// Runs the real Hermes runtime as an external process.
///
/// The process is supervised through `abe_model::process::supervise`, which
/// enforces a wall-clock timeout, an output limit and process-group
/// termination — the same supervision the formal-tool runners use.
#[derive(Clone, Debug)]
pub struct HermesRuntime {
    program: String,
    timeout: Duration,
    output_limit_bytes: usize,
}

impl Default for HermesRuntime {
    fn default() -> Self {
        Self {
            program: HERMES_PROGRAM.to_string(),
            timeout: Duration::from_secs(300),
            output_limit_bytes: 8 * 1024 * 1024,
        }
    }
}

impl HermesRuntime {
    /// A runtime bound to the `hermes` binary on `PATH`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Use a different program name or path.
    pub fn with_program(mut self, program: impl Into<String>) -> Self {
        self.program = program.into();
        self
    }

    /// Change the wall-clock timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Change the capture size limit.
    pub fn with_output_limit(mut self, limit: usize) -> Self {
        self.output_limit_bytes = limit;
        self
    }

    /// Run one real session and capture its `stream-json` output.
    pub fn run(&self, prompt: &str) -> Result<HermesRun, HermesError> {
        self.run_with_args(&[
            "chat".to_string(),
            "--format".to_string(),
            "stream-json".to_string(),
            "-q".to_string(),
            prompt.to_string(),
        ])
    }

    /// Resume a real session and capture the continuation.
    ///
    /// The runtime continues the same session: the session id stays the same
    /// and the tool calls of the continuation are new ones.
    pub fn resume(&self, session_id: &str, prompt: &str) -> Result<HermesRun, HermesError> {
        self.run_with_args(&[
            "chat".to_string(),
            "--format".to_string(),
            "stream-json".to_string(),
            "--resume".to_string(),
            session_id.to_string(),
            "-q".to_string(),
            prompt.to_string(),
        ])
    }

    fn run_with_args(&self, args: &[String]) -> Result<HermesRun, HermesError> {
        let mut argv = vec![self.program.clone()];
        argv.extend_from_slice(args);
        let supervised =
            abe_model::process::supervise(&argv, self.timeout, self.output_limit_bytes)
                .map_err(|detail| HermesError::Runtime { detail })?;
        Ok(HermesRun {
            stream: supervised.stdout,
            stderr: supervised.stderr,
            exit_code: supervised.exit_code,
            timed_out: supervised.timed_out,
            truncated: supervised.truncated,
        })
    }
}

fn stable_id(value: &str) -> Result<StableId, HermesError> {
    StableId::new(value).map_err(|error| HermesError::InvalidIdentifier {
        value: value.to_string(),
        detail: error.to_string(),
    })
}

/// Convert the runtime's unix-millisecond timestamp to RFC 3339 UTC.
///
/// Second precision, matching the repository's own timestamp helpers; the
/// event order is carried by `seq`, not by the timestamp.
///
/// A missing timestamp is normalised to `0` by [`parse_stream`]; it is
/// treated as unknown rather than fabricating the Unix epoch.
fn timestamp_rfc3339(millis: i64) -> String {
    if millis == 0 {
        return String::new();
    }
    format_rfc3339_utc(millis.div_euclid(1000))
}

/// Extract the exit code the runtime reported for a tool invocation.
///
/// The runtime reports the tool's result as a JSON document such as
/// `{"output": "...", "exit_code": 3, "error": null}`. Some runtimes (for
/// example Hermes) wrap the user command and echo the real exit code in the
/// output text (e.g. `EXIT_CODE=3`) while the JSON `exit_code` reflects the
/// wrapper command itself. The structured field wins when it is non-zero;
/// when it is absent or zero, fall back to the exit code echoed in the text.
fn tool_exit_code(output: &str) -> Option<i32> {
    let value: serde_json::Value = match serde_json::from_str(output) {
        Ok(value) => value,
        Err(_) => return None,
    };
    let structured = value
        .get("exit_code")
        .and_then(|code| code.as_i64())
        .and_then(|code| i32::try_from(code).ok());
    match structured {
        // The structured field wins when present: a real non-zero exit code
        // must not be masked by a wrapper's success, and a structured zero is
        // an honest success report rather than a signal to keep scanning the
        // output text for an echoed EXIT_CODE=<n>.
        Some(code) => Some(code),
        None => {
            // Fall back to an exit code echoed in the output text, for example
            // "EXIT_CODE=3", which some runtimes emit instead of a structured
            // non-zero exit code.
            let text = value
                .get("output")
                .and_then(|o| o.as_str())
                .unwrap_or(output);
            text.split_whitespace()
                .find_map(|word| word.strip_prefix("EXIT_CODE="))
                .and_then(|n| n.parse::<i32>().ok())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = concat!(
        r#"{"type": "system", "subtype": "init", "model": "", "session_id": "", "timestamp": 1798273072246}"#,
        "\n",
        r#"{"type": "tool_use", "name": "terminal", "tool_call_id": "call-cb7ccc49-b240-487a-b97b-fcf97be04c01", "input": {"command": "echo abe-td-001-probe"}, "timestamp": 1798273084021}"#,
        "\n",
        r#"{"type": "tool_result", "name": "terminal", "tool_call_id": "call-cb7ccc49-b240-487a-b97b-fcf97be04c01", "output": "abe-td-001-probe", "duration_ms": 519, "is_error": false, "timestamp": 1798273084540}"#,
        "\n",
        r#"{"type": "result", "session_id": "local-5374ba8924ad8e29bb78b9c62aad99b46ad0ff26fb957522540894efb2a56ddf", "exit_code": 0, "text": "done", "tokens": {"input": 1, "output": 2, "total": 3}, "duration_ms": 14584, "timestamp": 1798273086831}"#,
        "\n",
    );

    const FAILING: &str = concat!(
        r#"{"type": "tool_use", "name": "terminal", "tool_call_id": "call-fail-1", "input": {"command": "sh -c \"exit 3\""}, "timestamp": 1798273084021}"#,
        "\n",
        r#"{"type": "tool_result", "name": "terminal", "tool_call_id": "call-fail-1", "output": "{\"output\": \"\", \"exit_code\": 3, \"error\": null}", "duration_ms": 42, "is_error": true, "timestamp": 1798273084540}"#,
        "\n",
    );

    #[test]
    fn timestamps_convert_to_rfc3339_utc() {
        assert_eq!(timestamp_rfc3339(0), "");
        assert_eq!(timestamp_rfc3339(1_767_225_600_000), "2026-01-01T00:00:00Z");
        assert_eq!(timestamp_rfc3339(1_798_273_084_021), "2026-12-26T08:18:04Z");
    }

    #[test]
    fn a_malformed_line_is_rejected_rather_than_skipped() {
        let error = parse_stream(
            "{\"type\": \"system\", \"subtype\": \"init\", \"timestamp\": 1}\nnot json\n",
        )
        .expect_err("a malformed line must fail the parse");
        assert!(matches!(
            error,
            HermesError::MalformedStream { line: 2, .. }
        ));
    }

    #[test]
    fn unknown_event_types_are_counted_not_dropped() {
        let stream = "{\"type\": \"brand_new_event\", \"timestamp\": 1}\n";
        let events = parse_stream(stream).expect("an unknown type still parses");
        assert!(matches!(events[0], HermesEvent::Unrecognized { .. }));
    }

    #[test]
    fn mapping_binds_the_producer_to_every_originated_event() {
        let execution = HermesAdapter::new()
            .map_stream(SAMPLE)
            .expect("the sample stream maps");
        assert_eq!(
            execution.session_id.as_deref(),
            Some("local-5374ba8924ad8e29bb78b9c62aad99b46ad0ff26fb957522540894efb2a56ddf")
        );
        assert!(execution.completed);
        assert_eq!(execution.exit_code, Some(0));
        assert_eq!(execution.tool_calls.len(), 1);
        assert_eq!(execution.unrecognized_events, 0);
        assert!(
            execution
                .events
                .iter()
                .all(|event| event.producer.as_ref().map(|p| p.as_str()) == Some(HERMES_PRODUCER)),
            "every originated event carries the bound producer"
        );
        assert_eq!(
            execution.execution_id.as_str(),
            "exec:hermes-local-5374ba8924ad8e29bb78b9c62aad99b46ad0ff26fb957522540894efb2a56ddf"
        );
    }

    #[test]
    fn an_incomplete_session_still_gets_a_stable_execution_id() {
        let stream = concat!(
            r#"{"type": "tool_use", "name": "terminal", "tool_call_id": "call-1", "timestamp": 1}"#,
            "\n",
        );
        let first = HermesAdapter::new()
            .map_stream(stream)
            .expect("an incomplete stream still maps");
        let second = HermesAdapter::new()
            .map_stream(stream)
            .expect("an incomplete stream still maps");
        assert!(!first.completed);
        assert_eq!(first.execution_id, second.execution_id);
        assert!(first
            .execution_id
            .as_str()
            .starts_with("exec:hermes-partial-"));
    }

    #[test]
    fn a_failed_tool_call_is_recorded_as_failed_not_dropped() {
        let execution = HermesAdapter::new()
            .map_stream(FAILING)
            .expect("a failed tool call still maps");
        assert_eq!(execution.tool_calls.len(), 1);
        assert!(!execution.tool_calls[0].succeeded);
        assert_eq!(execution.tool_calls[0].exit_code, Some(3));
        assert_eq!(
            execution.evidence.len(),
            1,
            "the failed result is still evidence"
        );
    }

    #[test]
    fn a_failed_tool_call_produces_a_failure_event_not_a_completion() {
        let execution = HermesAdapter::new()
            .map_stream(FAILING)
            .expect("a failed tool call still maps");
        let ids: Vec<&str> = execution
            .events
            .iter()
            .map(|event| event.event_id.as_str())
            .collect();
        assert!(
            ids.iter().any(|id| id.ends_with(".failed")),
            "a failed call must produce a failure event: {ids:?}"
        );
        assert!(
            !ids.iter().any(|id| id.ends_with(".completed")),
            "a failed call must never produce a completion event: {ids:?}"
        );
    }

    #[test]
    fn the_exit_code_is_read_from_the_reported_tool_output() {
        assert_eq!(
            tool_exit_code(r#"{"output": "", "exit_code": 7, "error": null}"#),
            Some(7)
        );
        assert_eq!(
            tool_exit_code(r#"{"output": "x", "exit_code": 0}"#),
            Some(0)
        );
        assert_eq!(tool_exit_code("not json"), None);
        assert_eq!(tool_exit_code(r#"{"output": "x"}"#), None);
    }

    #[test]
    fn re_ingesting_a_segment_produces_no_new_events() {
        let adapter = HermesAdapter::new();
        let state = HermesIngestState::new("exec:hermes-test");
        let first = adapter
            .ingest(&state, SAMPLE)
            .expect("the sample stream ingests");
        assert!(!first.events.is_empty());
        assert!(first.duplicates.is_empty());

        let second = adapter
            .ingest(&first.state, SAMPLE)
            .expect("the repeated segment ingests");
        assert!(
            second.events.is_empty(),
            "a re-delivered segment must not produce a second event"
        );
        assert!(
            second
                .duplicates
                .contains(&"call-cb7ccc49-b240-487a-b97b-fcf97be04c01".to_string()),
            "the repeated tool call must be reported as a duplicate: {:?}",
            second.duplicates
        );
    }

    #[test]
    fn a_restarted_collector_continues_the_sequence_without_duplicates() {
        let adapter = HermesAdapter::new();
        let state = HermesIngestState::new("exec:hermes-test");
        let first = adapter
            .ingest(&state, SAMPLE)
            .expect("the first segment ingests");

        // The restart: a fresh recovery that only has the persisted state.
        let mut recovery = HermesRecovery::restore(adapter.clone(), first.state.clone());
        recovery
            .ingest_segment(SAMPLE)
            .expect("the repeated segment ingests after the restart");

        assert!(
            recovery.events().is_empty(),
            "the restart must not re-emit the already ingested events"
        );
        assert_eq!(
            recovery
                .duplicates()
                .iter()
                .filter(|id| id.starts_with("call-"))
                .count(),
            1,
            "the already ingested tool call must be reported once as a duplicate"
        );
        assert_eq!(
            recovery.state().next_seq,
            first.state.next_seq,
            "a restart that ingests nothing new must not advance the sequence"
        );
    }

    #[test]
    fn an_orphan_result_produces_evidence_but_no_event() {
        let adapter = HermesAdapter::new();
        let state = HermesIngestState::new("exec:hermes-test");
        let orphan = concat!(
            r#"{"type": "tool_result", "name": "terminal", "tool_call_id": "call-orphan", "output": "{\"output\": \"x\", \"exit_code\": 0}", "is_error": false, "timestamp": 1798273084540}"#,
            "\n",
        );
        let outcome = adapter
            .ingest(&state, orphan)
            .expect("an orphan result ingests");
        assert!(
            outcome.events.is_empty(),
            "an unobserved dispatch must not produce an event"
        );
        assert_eq!(outcome.orphans, vec!["call-orphan".to_string()]);
        assert_eq!(
            outcome.evidence.len(),
            1,
            "the payload is still real evidence"
        );
    }
}

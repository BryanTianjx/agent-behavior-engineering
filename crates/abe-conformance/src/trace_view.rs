//! Runtime dynamic views (ABE-VIS-001 §9 Phase 3):
//! Execution Timeline, Runtime Sequence, Agent State Monitor,
//! Tool Invocation Trace, and the Durable Execution recovery process.
//!
//! Every artifact is a **derived view**: it is projected from [`ExecutionTimeline`],
//! carrying the source trace digest (`source_trace_digest`) and a non-empty semantic-loss list,
//! so it can neither replace Runtime events as the source of fact nor feed back into the conformance verdict
//! (ABE-ENG-001 §7.2, §7.3).
//!
//! Event order is determined **only** by occurrence time; collection time is used only to flag lateness and collection lag.
//! The view does not re-decide out-of-order / missing — that belongs to [`crate::report::ConformanceEngine`],
//! the view only carries the conclusion.

use serde::{Deserialize, Serialize};

use crate::events::RuntimeEventKind;
use crate::trace::{ExecutionTimeline, TimelineEntry};

/// Runtime view transformation rule set version.
pub const RUNTIME_VIEW_RULE_SET_VERSION: &str = "0.1.0";

/// Runtime view kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeViewKind {
    /// Execution timeline (event occurrence order + offset + duration).
    Timeline,
    /// Runtime sequence diagram (Runtime / Agent / Policy / Tool interaction).
    Sequence,
    /// Agent state monitor (state transition trajectory).
    AgentState,
    /// Tool invocation trace (calls, rejections, retries).
    ToolTrace,
    /// Durable Execution recovery process (attempt boundaries).
    Recovery,
}

impl RuntimeViewKind {
    /// All views (in a fixed order, for deterministic output).
    pub fn all() -> [RuntimeViewKind; 5] {
        [
            RuntimeViewKind::Timeline,
            RuntimeViewKind::Sequence,
            RuntimeViewKind::AgentState,
            RuntimeViewKind::ToolTrace,
            RuntimeViewKind::Recovery,
        ]
    }

    /// Machine-readable name (the CLI uses these names too).
    pub fn as_str(&self) -> &'static str {
        match self {
            RuntimeViewKind::Timeline => "timeline",
            RuntimeViewKind::Sequence => "sequence",
            RuntimeViewKind::AgentState => "agent_state",
            RuntimeViewKind::ToolTrace => "tool_trace",
            RuntimeViewKind::Recovery => "recovery",
        }
    }

    /// Parse from a machine-readable name.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::all().into_iter().find(|kind| kind.as_str() == raw)
    }
}

/// A rendered Runtime view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeView {
    /// View kind.
    pub kind: RuntimeViewKind,
    /// Owning execution.
    pub execution_id: String,
    /// View content (Mermaid text).
    pub content: String,
    /// Always `true`: this artifact is a derived view, not a source of fact.
    pub is_derived_view: bool,
    /// Semantics this view cannot express (required and non-empty; must not be silently dropped).
    pub known_semantic_losses: Vec<String>,
    /// Source trace digest (consistent with [`ExecutionTimeline::source_digest`]; identifies the event set,
    /// excluding collection time, so the same event input can be compared across runs).
    pub source_trace_digest: String,
    /// Transformation rule set version.
    pub rule_set_version: String,
}

/// Render a single view.
pub fn render_runtime_view(kind: RuntimeViewKind, timeline: &ExecutionTimeline) -> RuntimeView {
    let content = match kind {
        RuntimeViewKind::Timeline => render_timeline(timeline),
        RuntimeViewKind::Sequence => render_sequence(timeline),
        RuntimeViewKind::AgentState => render_agent_state(timeline),
        RuntimeViewKind::ToolTrace => render_tool_trace(timeline),
        RuntimeViewKind::Recovery => render_recovery(timeline),
    };
    RuntimeView {
        kind,
        execution_id: timeline.execution_id.clone(),
        content,
        is_derived_view: true,
        known_semantic_losses: semantic_losses(kind),
        source_trace_digest: timeline.source_digest.as_str().to_string(),
        rule_set_version: RUNTIME_VIEW_RULE_SET_VERSION.to_string(),
    }
}

/// Render all views (in a fixed order).
pub fn render_runtime_views(timeline: &ExecutionTimeline) -> Vec<RuntimeView> {
    RuntimeViewKind::all()
        .into_iter()
        .map(|kind| render_runtime_view(kind, timeline))
        .collect()
}

fn semantic_losses(kind: RuntimeViewKind) -> Vec<String> {
    let common =
        "timestamps have second precision: fractional seconds are truncated before ordering";
    let losses: &[&str] = match kind {
        RuntimeViewKind::Timeline => &[
            common,
            "event payloads are not part of RuntimeEvent, so only identifiers and states are shown",
        ],
        RuntimeViewKind::Sequence => &[
            common,
            "participants are inferred from the event kind; RuntimeEvent carries no actor identity",
        ],
        RuntimeViewKind::AgentState => &[
            common,
            "only state transitions are projected; rejected actions are not state changes",
        ],
        RuntimeViewKind::ToolTrace => &[
            common,
            "tool inputs and outputs are not part of RuntimeEvent; retries are inferred from repeated actions across attempts",
            "arrows chain events in occurrence order only: a rejection is not causally linked to the call it blocked",
        ],
        RuntimeViewKind::Recovery => &[
            common,
            "checkpoint contents are not represented in RuntimeEvent; recovery boundaries are derived from attempt_id changes only",
        ],
    };
    losses.iter().map(|loss| (*loss).to_string()).collect()
}

// ---------------------------------------------------------------------------
// Mermaid text utilities
// ---------------------------------------------------------------------------

/// Mermaid node / subgraph identifiers: keep only alphanumerics and underscores, to avoid syntax injection.
fn mermaid_id(raw: &str) -> String {
    let mut id = String::with_capacity(raw.len());
    for character in raw.chars() {
        if character.is_ascii_alphanumeric() || character == '_' {
            id.push(character);
        } else {
            id.push('_');
        }
    }
    if id.is_empty() {
        id.push_str("node");
    }
    id
}

/// Mermaid label text: strip newlines and quotes, to avoid breaking the `["..."]` syntax.
fn mermaid_label(raw: &str) -> String {
    raw.replace(['\n', '\r'], " ").replace('"', "'")
}

/// `2026-11-28T10:00:03Z` → `10:00:03` (returned as-is when unparseable).
fn clock(raw: &str) -> String {
    raw.split_once('T')
        .map(|(_, time)| time.trim_end_matches('Z').to_string())
        .unwrap_or_else(|| raw.to_string())
}

fn transition_ref(entry: &TimelineEntry) -> Option<&str> {
    entry
        .event
        .behavior_element_refs
        .iter()
        .find_map(|reference| reference.strip_prefix("transition:"))
}

fn rejection_reason(entry: &TimelineEntry) -> Option<&str> {
    entry
        .event
        .behavior_element_refs
        .iter()
        .find_map(|reference| reference.strip_prefix("rejection:"))
}

fn action_name(entry: &TimelineEntry) -> Option<&str> {
    entry.event.action_id.as_ref().map(|action| action.as_str())
}

fn duration_label(duration: Option<u64>) -> String {
    duration.map_or_else(|| "-".to_string(), |value| format!("{value}s"))
}

// ---------------------------------------------------------------------------
// Execution Timeline
// ---------------------------------------------------------------------------

fn render_timeline(timeline: &ExecutionTimeline) -> String {
    let mut output = String::from("flowchart LR\n");
    if timeline.entries.is_empty() {
        output.push_str("  %% no runtime events captured\n");
        return output;
    }
    output.push_str(&format!(
        "  %% execution {} — {} event(s), span {}, order established: {}, out of order: {}\n",
        mermaid_label(&timeline.execution_id),
        timeline.entries.len(),
        duration_label(timeline.duration_seconds),
        timeline.order_established,
        timeline.out_of_order,
    ));
    for (index, entry) in timeline.entries.iter().enumerate() {
        let late = if entry.late {
            format!(", late +{}s", entry.late_by_seconds.unwrap_or(0))
        } else {
            String::new()
        };
        let label = format!(
            "{} {} @{} Δ{}{}",
            entry.event_id(),
            entry.kind().as_str(),
            clock(&entry.occurred_at),
            duration_label(entry.duration_seconds),
            late,
        );
        output.push_str(&format!("  n{index}[\"{}\"]\n", mermaid_label(&label)));
        if index > 0 {
            output.push_str(&format!("  n{} --> n{index}\n", index - 1));
        }
    }
    output.push_str("  classDef lateEvent fill:#ffe3e3,stroke:#c92a2a,color:#1a1a1a\n");
    for (index, entry) in timeline.entries.iter().enumerate() {
        if entry.late {
            output.push_str(&format!("  class n{index} lateEvent\n"));
        }
    }
    output
}

// ---------------------------------------------------------------------------
// Runtime Sequence
// ---------------------------------------------------------------------------

fn render_sequence(timeline: &ExecutionTimeline) -> String {
    let mut output = String::from("sequenceDiagram\n");
    output.push_str("  participant A as Agent\n");
    output.push_str("  participant R as Runtime\n");
    output.push_str("  participant P as Policy\n");
    output.push_str("  participant T as Tool\n");
    if timeline.entries.is_empty() {
        output.push_str("  %% no runtime events captured\n");
        return output;
    }
    for entry in &timeline.entries {
        let at = clock(&entry.occurred_at);
        let line = match entry.kind() {
            RuntimeEventKind::StateTransition => {
                let source = entry
                    .event
                    .source_state
                    .as_ref()
                    .map(|state| state.as_str())
                    .unwrap_or("?");
                let target = entry.target_state().unwrap_or("?");
                format!("  R->>A: {source} -> {target} @{at}")
            }
            RuntimeEventKind::ActionDispatched => format!(
                "  A->>R: dispatch {} @{at}",
                action_name(entry).unwrap_or("(unnamed action)")
            ),
            RuntimeEventKind::ActionRejected => format!(
                "  R-->>A: rejected {} [{}] @{at}",
                action_name(entry).unwrap_or("(unnamed action)"),
                rejection_reason(entry).unwrap_or("unspecified")
            ),
            RuntimeEventKind::ToolCall => format!(
                "  R->>T: {} ({}) @{at}",
                action_name(entry).unwrap_or("(unnamed action)"),
                entry
                    .event
                    .tool_call_id
                    .as_ref()
                    .map(|call| call.as_str())
                    .unwrap_or("no tool_call_id")
            ),
            RuntimeEventKind::EvidenceProduced => {
                format!("  T->>R: evidence {} @{at}", entry.event_id())
            }
            RuntimeEventKind::ExecutionCompleted => {
                format!("  R->>A: execution completed @{at}")
            }
        };
        output.push_str(&mermaid_label(&line));
        output.push('\n');
    }
    if timeline.late_events > 0 {
        output.push_str(&format!(
            "  Note over R,A: {} event(s) arrived late; the sequence is ordered by occurrence time\n",
            timeline.late_events
        ));
    }
    output
}

// ---------------------------------------------------------------------------
// Agent State Monitor
// ---------------------------------------------------------------------------

fn render_agent_state(timeline: &ExecutionTimeline) -> String {
    let mut output = String::from("stateDiagram-v2\n");
    let transitions: Vec<&TimelineEntry> = timeline.transitions().collect();
    if transitions.is_empty() {
        output.push_str("  %% no state transitions captured\n");
        return output;
    }
    if let Some(initial) = transitions
        .first()
        .and_then(|entry| entry.event.source_state.as_ref())
    {
        output.push_str(&format!("  [*] --> {}\n", mermaid_id(initial.as_str())));
    }
    for entry in &transitions {
        let (Some(source), Some(target)) = (&entry.event.source_state, &entry.event.target_state)
        else {
            continue;
        };
        let trigger = transition_ref(entry);
        let label = match trigger {
            Some(trigger) => format!("{trigger} @{}", clock(&entry.occurred_at)),
            None => format!("@{}", clock(&entry.occurred_at)),
        };
        output.push_str(&format!(
            "  {} --> {}: {}\n",
            mermaid_id(source.as_str()),
            mermaid_id(target.as_str()),
            mermaid_label(&label)
        ));
    }
    if let Some(last) = transitions
        .last()
        .and_then(|entry| entry.event.target_state.as_ref())
    {
        output.push_str(&format!("  {} --> [*]\n", mermaid_id(last.as_str())));
    }
    output
}

// ---------------------------------------------------------------------------
// Tool Invocation Trace
// ---------------------------------------------------------------------------

/// Tool calls and rejections are generated in a **single pass** over [`ExecutionTimeline::entries`]:
/// node order = occurrence-time order; the interleaving across kinds must not be regrouped.
fn render_tool_trace(timeline: &ExecutionTimeline) -> String {
    let mut output = String::from("flowchart TD\n");

    // The same action appearing in an earlier attempt → treat as a retry (do not infer new attempt semantics).
    let mut seen_actions: Vec<(String, Option<String>)> = Vec::new();
    let mut previous_node: Option<String> = None;
    let mut call_index = 0usize;
    let mut rejection_index = 0usize;
    let mut rejection_nodes: Vec<String> = Vec::new();

    for entry in &timeline.entries {
        match entry.kind() {
            RuntimeEventKind::ToolCall => {
                let index = call_index;
                call_index += 1;
                let node = format!("call{index}");
                let action = action_name(entry).unwrap_or("(unnamed action)").to_string();
                let attempt = entry
                    .event
                    .attempt_id
                    .as_ref()
                    .map(|attempt| attempt.as_str().to_string());
                let retry = seen_actions
                    .iter()
                    .any(|(seen, seen_attempt)| seen == &action && seen_attempt != &attempt);
                seen_actions.push((action.clone(), attempt.clone()));
                let label = format!(
                    "{}{} {} @{} Δ{}",
                    if retry { "retry: " } else { "" },
                    action,
                    entry
                        .event
                        .tool_call_id
                        .as_ref()
                        .map(|call| call.as_str())
                        .unwrap_or("(no tool_call_id)"),
                    clock(&entry.occurred_at),
                    duration_label(entry.duration_seconds),
                );
                output.push_str(&format!("  {node}[\"{}\"]\n", mermaid_label(&label)));
                if let Some(previous) = &previous_node {
                    output.push_str(&format!("  {previous} --> {node}\n"));
                }
                previous_node = Some(node);
                if let Some(attempt) = attempt {
                    output.push_str(&format!(
                        "  call{index} -.- note{index}>\"attempt {}\"\n",
                        mermaid_label(&attempt)
                    ));
                }
            }
            RuntimeEventKind::ActionRejected => {
                let index = rejection_index;
                rejection_index += 1;
                let node = format!("reject{index}");
                let label = format!(
                    "rejected {} [{}] @{}",
                    action_name(entry).unwrap_or("(unnamed action)"),
                    rejection_reason(entry).unwrap_or("unspecified"),
                    clock(&entry.occurred_at),
                );
                output.push_str(&format!("  {node}[\"{}\"]\n", mermaid_label(&label)));
                if let Some(previous) = &previous_node {
                    output.push_str(&format!("  {previous} --> {node}\n"));
                }
                previous_node = Some(node.clone());
                rejection_nodes.push(node);
            }
            _ => {}
        }
    }

    if previous_node.is_none() {
        return String::from("flowchart TD\n  %% no tool invocations or rejections captured\n");
    }
    if !rejection_nodes.is_empty() {
        output.push_str("  classDef rejected fill:#ffe3e3,stroke:#c92a2a,color:#1a1a1a\n");
        for node in &rejection_nodes {
            output.push_str(&format!("  class {node} rejected\n"));
        }
    }
    output
}

// ---------------------------------------------------------------------------
// Durable Execution recovery process
// ---------------------------------------------------------------------------

fn render_recovery(timeline: &ExecutionTimeline) -> String {
    let mut output = String::from("flowchart TD\n");
    if timeline.entries.is_empty() {
        output.push_str("  %% no runtime events captured\n");
        return output;
    }

    // Group by attempt: keep first-appearance order; events without an attempt go into the unlabeled group.
    let mut groups: Vec<(Option<String>, Vec<&TimelineEntry>)> = Vec::new();
    for entry in &timeline.entries {
        let attempt = entry
            .event
            .attempt_id
            .as_ref()
            .map(|value| value.as_str().to_string());
        match groups.iter_mut().find(|(existing, _)| existing == &attempt) {
            Some((_, events)) => events.push(entry),
            None => groups.push((attempt, vec![entry])),
        }
    }

    let mut boundaries = 0usize;
    let mut previous_attempt: Option<&Option<String>> = None;
    for (index, (attempt, events)) in groups.iter().enumerate() {
        let group_id = format!("attempt_group{index}");
        let label = match attempt {
            Some(attempt) => format!("{attempt} ({} event(s))", events.len()),
            None => format!("unlabeled ({} event(s))", events.len()),
        };
        output.push_str(&format!(
            "  subgraph {group_id}[\"{}\"]\n",
            mermaid_label(&label)
        ));
        output.push_str("    direction LR\n");
        for (event_index, entry) in events.iter().enumerate() {
            let node = format!("{group_id}_e{event_index}");
            let detail = match entry.kind() {
                RuntimeEventKind::StateTransition => format!(
                    "{} -> {}",
                    entry
                        .event
                        .source_state
                        .as_ref()
                        .map(|state| state.as_str())
                        .unwrap_or("?"),
                    entry.target_state().unwrap_or("?")
                ),
                RuntimeEventKind::ToolCall => format!(
                    "tool {} ({})",
                    action_name(entry).unwrap_or("?"),
                    entry
                        .event
                        .tool_call_id
                        .as_ref()
                        .map(|call| call.as_str())
                        .unwrap_or("no id")
                ),
                kind => kind.as_str().to_string(),
            };
            let text = format!(
                "{} {} @{}",
                entry.event_id(),
                detail,
                clock(&entry.occurred_at)
            );
            output.push_str(&format!("    {node}[\"{}\"]\n", mermaid_label(&text)));
            if event_index > 0 {
                output.push_str(&format!("    {group_id}_e{} --> {node}\n", event_index - 1));
            }
        }
        output.push_str("  end\n");

        if let Some(previous) = previous_attempt {
            if let (Some(previous), Some(current)) = (previous.as_ref(), attempt.as_ref()) {
                if previous != current {
                    output.push_str(&format!(
                        "  attempt_group{} -->|resume / retry| {group_id}\n",
                        index - 1
                    ));
                    boundaries += 1;
                }
            }
        }
        previous_attempt = Some(attempt);
    }

    output.push_str(&format!(
        "  %% recovery boundaries (attempt_id changes): {boundaries}\n"
    ));
    if boundaries == 0 {
        output.push_str(
            "  %% no durable recovery boundary observed — do not read this view as evidence of recovery\n",
        );
    }
    output
}

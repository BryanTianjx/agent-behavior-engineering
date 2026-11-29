//! Runtime 动态视图（ABE-VIS-001 §9 Phase 3）：
//! Execution Timeline、Runtime Sequence、Agent State Monitor、
//! Tool Invocation Trace、Durable Execution 恢复过程。
//!
//! 所有产物都是**派生视图**：它们从 [`ExecutionTimeline`] 投影而来，
//! 携带来源轨迹摘要（`source_trace_digest`）与非空语义损失清单，
//! 既不能替代 Runtime 事件成为事实来源，也不得反馈到符合性判定中
//! （ABE-ENG-001 §7.2、§7.3）。
//!
//! 事件顺序**只**由发生时间决定；采集时间只用于标注迟到与采集滞后。
//! 视图不重新判定乱序/缺失 —— 那属于 [`crate::report::ConformanceEngine`]，
//! 视图只搬运结论。

use serde::{Deserialize, Serialize};

use crate::events::RuntimeEventKind;
use crate::trace::{ExecutionTimeline, TimelineEntry};

/// Runtime 视图转换规则集版本。
pub const RUNTIME_VIEW_RULE_SET_VERSION: &str = "0.1.0";

/// Runtime 视图种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeViewKind {
    /// 执行时间线（事件发生顺序 + 偏移 + 耗时）。
    Timeline,
    /// 运行时时序图（Runtime / Agent / Policy / Tool 交互）。
    Sequence,
    /// Agent 状态监视（状态迁移轨迹）。
    AgentState,
    /// 工具调用轨迹（调用、拒绝、重试）。
    ToolTrace,
    /// Durable Execution 恢复过程（attempt 边界）。
    Recovery,
}

impl RuntimeViewKind {
    /// 全部视图（固定顺序，保证输出确定性）。
    pub fn all() -> [RuntimeViewKind; 5] {
        [
            RuntimeViewKind::Timeline,
            RuntimeViewKind::Sequence,
            RuntimeViewKind::AgentState,
            RuntimeViewKind::ToolTrace,
            RuntimeViewKind::Recovery,
        ]
    }

    /// 机器可读名称（CLI 也使用这组名称）。
    pub fn as_str(&self) -> &'static str {
        match self {
            RuntimeViewKind::Timeline => "timeline",
            RuntimeViewKind::Sequence => "sequence",
            RuntimeViewKind::AgentState => "agent_state",
            RuntimeViewKind::ToolTrace => "tool_trace",
            RuntimeViewKind::Recovery => "recovery",
        }
    }

    /// 由机器可读名称解析。
    pub fn parse(raw: &str) -> Option<Self> {
        Self::all().into_iter().find(|kind| kind.as_str() == raw)
    }
}

/// 渲染后的 Runtime 视图。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeView {
    /// 视图种类。
    pub kind: RuntimeViewKind,
    /// 所属执行。
    pub execution_id: String,
    /// 视图内容（Mermaid 文本）。
    pub content: String,
    /// 恒为 `true`：本产物是派生视图，不是事实来源。
    pub is_derived_view: bool,
    /// 该视图无法表达的语义（必填且非空，不得静默丢弃）。
    pub known_semantic_losses: Vec<String>,
    /// 来源轨迹摘要（与 [`ExecutionTimeline::source_digest`] 一致；事件集身份，
    /// 不含采集时间，故同一份事件输入可跨运行比对）。
    pub source_trace_digest: String,
    /// 转换规则集版本。
    pub rule_set_version: String,
}

/// 渲染单个视图。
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

/// 渲染全部视图（固定顺序）。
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
// Mermaid 文本工具
// ---------------------------------------------------------------------------

/// Mermaid 节点 / 子图标识：仅保留字母数字与下划线，避免语法注入。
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

/// Mermaid 标签文本：去除换行与引号，避免破坏 `["..."]` 语法。
fn mermaid_label(raw: &str) -> String {
    raw.replace(['\n', '\r'], " ").replace('"', "'")
}

/// `2026-11-28T10:00:03Z` → `10:00:03`（不可解析时原样返回）。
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

/// 工具调用与拒绝按 [`ExecutionTimeline::entries`] **单遍**生成：
/// 节点顺序 = 发生时间顺序，跨种类的先后不得被分组重排。
fn render_tool_trace(timeline: &ExecutionTimeline) -> String {
    let mut output = String::from("flowchart TD\n");

    // 同一动作在更早的 attempt 中出现过 → 视为重试（不推断新的 attempt 语义）。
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
// Durable Execution 恢复过程
// ---------------------------------------------------------------------------

fn render_recovery(timeline: &ExecutionTimeline) -> String {
    let mut output = String::from("flowchart TD\n");
    if timeline.entries.is_empty() {
        output.push_str("  %% no runtime events captured\n");
        return output;
    }

    // attempt 分组：保持首次出现的顺序；未标注 attempt 的事件归入 unlabeled 组。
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

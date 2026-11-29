//! 执行轨迹重建：Runtime 事件采集、发生/采集双时间与执行时间线（ABE-VIS-001 §3.3、§9 Phase 3）。
//!
//! 本模块是**读取侧**：它消费 Runtime 已经产生的 [`RuntimeEvent`]，把它投影成
//! 可复核的执行时间线；它既不改写事件，也不写回 Runtime 状态。
//!
//! 三个不可混淆的时间概念：
//!
//! | 概念 | 载体 | 含义 |
//! | --- | --- | --- |
//! | **发生时间**（occurrence time） | `RuntimeEvent::observed_at` | Runtime 观察到事实的时刻，由事件生产者给出 |
//! | **采集时间**（collection time） | [`CollectedEvent::collected_at`] | Collector 拿到事件的时刻 |
//! | **到达序号**（arrival sequence） | [`CollectedEvent::arrival_seq`] | 采集顺序，用于稳定排序与迟到判定 |
//!
//! 时间线**按发生时间排序**；采集时间只用于诊断（采集滞后、迟到事件），
//! 不参与排序。二者可以不同，且不同不会改变事件顺序。
//!
//! # 来源摘要（`source_digest`）的身份口径
//!
//! 时间线的 [`ExecutionTimeline::source_digest`] 是**事件集身份**：由执行标识、
//! 事件标识、到达序、发生时间与事件种类决定，**不包含采集时间**。
//! 因此同一份事件输入（同一到达序）在任意一次运行中都得到同一摘要，可用于把
//! 「视图 ↔ 轨迹」的对应关系跨运行核对；采集时间只出现在时间线条目与采集诊断里，
//! 不参与身份（QA-004）。
//!
//! # 复用既有判定，不另起一套
//!
//! 乱序、缺失、时钟偏差、重复标识的处理全部复用 ABE-E5-01 的判定：
//! 时间线内嵌 [`ConformanceEngine`] 产出的 [`ConformanceReport`]，
//! 诊断码（`ABE-CONF-011/012/013/014/015/016/017`）与 `abe conformance` 完全一致。
//! 可视化层**不得**把 `PARTIAL` / `INCONCLUSIVE` 升级为通过 ——
//! [`ExecutionTimeline::conformance`] 是原样搬运的判定结果。
//!
//! 重复事件沿用同一「重复标识幂等忽略」规则（`ABE-CONF-012` 家族）：
//! 同一 `(execution_id, event_id)` 只保留首次采集的记录，
//! 后续重复被丢弃并留下 warning 级诊断。
//!
//! # fail-closed
//!
//! `observed_at` 不可解析时，[`ExecutionTimeline::order_established`] 为 `false`，
//! 事件退回到达顺序排在末尾，并保留 `ABE-CONF-013` 错误诊断。
//! 本模块**不会**把不可解析的时间戳当成「时间一致」。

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

/// 采集到的一次 Runtime 事件。
///
/// `event.observed_at` 与 `collected_at` 是**两个独立字段**：
/// 前者是事件发生时间，后者是采集时间。任何试图用其中一个替代另一个的
/// 排序/判定都会破坏本模块的时间语义。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedEvent {
    /// Runtime 事件本体（`observed_at` 为发生时间）。
    pub event: RuntimeEvent,
    /// 采集时间（Collector 观察到事件的时刻，RFC 3339 UTC）。
    pub collected_at: String,
    /// 采集到达序号（1-based；同一执行内单调递增）。
    pub arrival_seq: u64,
}

impl CollectedEvent {
    /// 事件发生时间（Runtime 自报）。
    pub fn occurred_at(&self) -> &str {
        &self.event.observed_at
    }

    /// 采集时间（Collector 打戳）。
    pub fn collected_at(&self) -> &str {
        &self.collected_at
    }

    /// 事件标识。
    pub fn event_id(&self) -> &StableId {
        &self.event.event_id
    }
}

/// Runtime 事件源。
///
/// 采集是增量式的：每次 [`RuntimeEventSource::drain`] 只返回自上次调用以来
/// 新增的事件。实现方必须保证不重复交付同一条事件；重复仍会被 Collector
/// 幂等忽略，但那属于兜底，不应依赖。
pub trait RuntimeEventSource {
    /// 取走当前可用的新事件（可能为空）。
    fn drain(&mut self) -> Vec<RuntimeEvent>;
}

impl RuntimeEventSource for Vec<RuntimeEvent> {
    fn drain(&mut self) -> Vec<RuntimeEvent> {
        std::mem::take(self)
    }
}

/// 参考 Runtime 的增量事件源（真实执行事件）。
///
/// `ReferenceRuntime` 是追加写入的事件流；本适配器用游标保证每批只交付新事件。
pub struct ReferenceRuntimeSource<'a> {
    runtime: &'a ReferenceRuntime,
    cursor: usize,
}

impl<'a> ReferenceRuntimeSource<'a> {
    /// 从参考 Runtime 的事件流起点开始采集。
    pub fn new(runtime: &'a ReferenceRuntime) -> Self {
        Self { runtime, cursor: 0 }
    }

    /// 已交付的事件数量。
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

/// 单批采集结果。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionBatch {
    /// 本批接受（去重后）的事件数。
    pub accepted: usize,
    /// 本批被幂等忽略的重复事件数。
    pub duplicates: usize,
    /// 本批最后一次打戳的采集时间（无事件时为空串）。
    pub collected_at: String,
}

/// Runtime 事件采集器。
///
/// - 为每条事件打上采集时间与到达序号；
/// - 按 `(execution_id, event_id)` 幂等去重（同一执行内的重复标识只保留首次）；
/// - 记录重复事件诊断（`ABE-CONF-012` 家族：重复标识幂等忽略）。
///
/// 默认时钟是系统 UTC 时间；测试可注入确定性时钟
/// （[`RuntimeEventCollector::with_clock`]），从而分离「发生时间」与「采集时间」。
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
    /// 使用系统时钟构造采集器。
    pub fn new() -> Self {
        Self::with_clock(timeline::now_rfc3339)
    }

    /// 使用注入时钟构造采集器。
    pub fn with_clock(clock: impl FnMut() -> String + 'static) -> Self {
        Self {
            collected: Vec::new(),
            diagnostics: Vec::new(),
            duplicate_event_ids: Vec::new(),
            next_arrival_seq: 0,
            clock: Box::new(clock),
        }
    }

    /// 采集一个事件源当前可用的全部事件。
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

    /// 已采集（去重后、按到达顺序）的事件。
    pub fn collected(&self) -> &[CollectedEvent] {
        &self.collected
    }

    /// 采集层诊断（重复标识幂等）。
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// 被幂等忽略的重复事件标识。
    pub fn duplicate_event_ids(&self) -> &[String] {
        &self.duplicate_event_ids
    }

    /// 取出采集结果。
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

/// 时间线条目（按发生时间排序后的一行）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineEntry {
    /// 采集到达序号（保留原始采集顺序）。
    pub arrival_seq: u64,
    /// 事件发生时间（= `event.observed_at`）。
    pub occurred_at: String,
    /// 采集时间。
    pub collected_at: String,
    /// 相对时间线起点（最早发生时间）的偏移秒数；不可解析时为 `None`。
    pub offset_seconds: Option<i64>,
    /// 本事件到下一个事件（按发生序）的耗时秒数；最后一条或不可解析时为 `None`。
    pub duration_seconds: Option<u64>,
    /// 采集时是否迟到：发生时间早于「已采集事件的最大发生时间」。
    pub late: bool,
    /// 迟到量（秒）：被晚采集的事件超越了多少秒。
    pub late_by_seconds: Option<u64>,
    /// 采集滞后：`collected_at - occurred_at`（秒）；负值表示采集时钟早于事件时钟。
    pub collection_lag_seconds: Option<i64>,
    /// 事件本体。
    pub event: RuntimeEvent,
}

impl TimelineEntry {
    /// 事件种类。
    pub fn kind(&self) -> RuntimeEventKind {
        self.event.kind
    }

    /// 事件标识。
    pub fn event_id(&self) -> &str {
        self.event.event_id.as_str()
    }

    /// 状态转换的目标状态（非状态转换事件为 `None`）。
    pub fn target_state(&self) -> Option<&str> {
        self.event.target_state.as_ref().map(StableId::as_str)
    }
}

/// 一次执行的时间线。
///
/// `conformance` 是既有判定（ABE-E5-01）的原样结果：本结构只增加
/// 排序、耗时与采集侧事实，**不**改写状态。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionTimeline {
    /// 执行标识。
    pub execution_id: String,
    /// 按发生时间排序的条目。
    pub entries: Vec<TimelineEntry>,
    /// 首末事件的发生时间差（秒）；无事件时 `None`。
    pub duration_seconds: Option<u64>,
    /// 全部事件的发生时间是否都可解析（可建立时间序）。
    pub order_established: bool,
    /// 是否存在乱序（含不可解析时间戳）—— 与 `ABE-CONF-013` 的口径一致。
    pub out_of_order: bool,
    /// 迟到事件数量。
    pub late_events: usize,
    /// 最大采集滞后（秒，仅计非负值）。
    pub max_collection_lag_seconds: Option<u64>,
    /// 既有符合性判定（`abe-conformance` 的 ConformanceEngine）。
    pub conformance: ConformanceReport,
    /// 采集层诊断（重复标识幂等）。
    pub collection_diagnostics: Vec<Diagnostic>,
    /// 轨迹来源摘要：执行标识 + 事件标识 + 到达序 + 发生时间 + 事件种类的规范文本；
    /// **不含采集时间**，故同一份事件输入可跨运行复现（事件集身份，QA-004）。
    pub source_digest: Digest,
}

impl ExecutionTimeline {
    /// 符合性结论（原样来自既有判定）。
    pub fn status(&self) -> ConformanceStatus {
        self.conformance.status
    }

    /// 违规记录（原样来自既有判定）。
    pub fn violations(&self) -> &[Violation] {
        &self.conformance.violations
    }

    /// 全部诊断：采集层 + 既有符合性判定。
    pub fn diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        self.collection_diagnostics
            .iter()
            .chain(self.conformance.diagnostics.iter())
    }

    /// 是否出现某条诊断码。
    pub fn has_diagnostic(&self, category: DiagnosticCategory, number: u16) -> bool {
        self.diagnostics().any(|diagnostic| {
            diagnostic.code.category() == category && diagnostic.code.number() == number
        })
    }

    /// 状态转换（按发生序）。
    pub fn transitions(&self) -> impl Iterator<Item = &TimelineEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.kind() == RuntimeEventKind::StateTransition)
    }

    /// 工具调用（按发生序）。
    pub fn tool_calls(&self) -> impl Iterator<Item = &TimelineEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.kind() == RuntimeEventKind::ToolCall)
    }
}

/// 重建时间线（默认判定引擎）。
pub fn reconstruct_execution_timelines(
    contract: &RuntimeContract,
    collected: &[CollectedEvent],
    evidence: &[EvidenceEnvelope],
) -> Vec<ExecutionTimeline> {
    reconstruct_with_engine(&ConformanceEngine::new(), contract, collected, evidence)
}

/// 用指定判定引擎重建时间线。
///
/// 事件按 `execution_id` 分组；每组独立判定、独立成线。判定调用的是
/// [`ConformanceEngine::check`] —— 与 `abe conformance` 同一条代码路径，
/// 因此乱序 / 缺失 / 时钟偏差 / 证据伪造的结论不会漂移。
///
/// 口径说明：证据判定作用于**传入的整份证据集合**（与 `abe conformance`
/// 相同），不按 `execution_id` 过滤。因此多执行时间线共享同一份证据结论，
/// 不得把它读成「某个执行单独通过了证据要求」。
pub fn reconstruct_with_engine(
    engine: &ConformanceEngine,
    contract: &RuntimeContract,
    collected: &[CollectedEvent],
    evidence: &[EvidenceEnvelope],
) -> Vec<ExecutionTimeline> {
    rebuild(engine, contract, collected, evidence, None)
}

/// 重建时间线，并用载荷仓库重算证据完整性（`ABE-CONF-016`）。
///
/// 与 [`reconstruct_with_engine`] 的唯一区别是判定走
/// [`ConformanceEngine::check_with_payloads`]，因此证据伪造类 fixture
/// 的结论与 `abe conformance --payload-root` 一致。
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

/// 按 `event_id` 幂等去重（防御式：Collector 之外的调用方可能直接构造轨迹）。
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
    // 既有判定：按采集（声明）顺序喂给引擎，才能复现「声明顺序 vs 发生时间」的乱序判定。
    let raw_events: Vec<RuntimeEvent> = collected.iter().map(|item| item.event.clone()).collect();
    let conformance = match payloads {
        Some(payloads) => engine.check_with_payloads(contract, &raw_events, evidence, payloads),
        None => engine.check(contract, &raw_events, evidence),
    };

    // 到达顺序视角：迟到判定与采集滞后。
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

    // 发生时间视角：排序（不可解析的事件排末尾，保持到达顺序）。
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

/// 轨迹身份摘要：执行标识 + 事件标识 + 到达序 + 发生时间 + 事件种类的规范文本。
///
/// 视图产物携带该摘要，便于事后核对「视图对应哪一份轨迹」。
///
/// **不含采集时间**（`collected_at`）：采集时间是每次运行的墙钟，把它算进摘要会让
/// 同一份事件在不同运行中得到不同摘要，摘要便不能作为「视图 ↔ 轨迹」的跨运行身份
/// （QA-004）。摘要口径 = 事件集身份（含到达序）：同一份事件输入（同一到达序）
/// 在任意一次运行中都得到相同摘要；到达序变化即另一条轨迹，摘要随之改变。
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

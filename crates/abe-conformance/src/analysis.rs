//! 行为符合性与可信保证分析（ABE-VIS-001 §9 Phase 4）。
//!
//! 三条输入，一份结论：
//! - **设计模型**：Canonical IR（判据，`ABE-ADR-001`）；
//! - **实际行为**：Runtime 事件轨迹（[`ExecutionTimeline`]，按发生时间排序）；
//! - **既有结论**：[`crate::report::ConformanceEngine`] 的四态判定 —— 本模块
//!   **复用**它，不重新判定符合性。
//!
//! 硬约束（ABE-VIS-001 §7.1、§3.5）：
//!
//! 1. `Uncovered`（设计路径尚未被执行覆盖）是**覆盖度**指标，
//!    在 ABE 的符合性四态（`CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` /
//!    `INCONCLUSIVE`）中**没有对应值**，因此不进 `ConformanceReport.status`，
//!    由 [`CoverageReport::uncovered`] 独立承载。
//! 2. 覆盖率的分母是 **IR 模型元素总数**（状态 / 转换 / 动作），
//!    **不是**图形节点数、Mermaid 行数或测试用例数。
//! 3. `UNKNOWN` / 证据缺失不得映射为「通过」：本模块只搬运判定，不放大结论；
//!    证据不足时给出 `INCONCLUSIVE` / `PARTIAL` 对应的
//!    [`AnalysisOutcome::Inconclusive`] 事实，不给出「符合」。
//!
//! 视图同样声明语义损失（[`DesignRuntimeComparison::known_semantic_losses`]）：
//! 无法比较的维度写清楚，不静默丢弃。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use abe_ir::{BehaviorTransition, CanonicalIrPackage};

use crate::events::RuntimeEventKind;
use crate::report::ConformanceStatus;
use crate::trace::{ExecutionTimeline, TimelineEntry};

/// 行为分析规则集版本。
pub const ANALYSIS_RULE_SET_VERSION: &str = "0.1.0";

/// 覆盖率分母口径（强制，ABE-VIS-001 §3.5）。
const DENOMINATOR_BASIS: &str = "denominator = the number of canonical IR model elements of that kind \
(states / transitions / actions), never a diagram node count, Mermaid line count or test-case count";

/// 覆盖率分子口径（统计范围）。
const COUNTING_SCOPE: &str = "numerator = model elements observed in the runtime event stream: \
transitions by an explicit `transition:<id>` reference whose states agree with the event, or — when \
no reference is present — by a unique (source, target) match; states by appearing as the source or \
target of an executed transition; actions by an executed tool call / dispatched action. Rejected \
attempts are attempts, not executions, and never count as covered";

/// 覆盖率证据来源。
const COVERAGE_EVIDENCE_SOURCE: &str =
    "runtime events of this execution (timeline order) cross-checked against the canonical IR";

/// 五种分析结果（ABE-VIS-001 §7.1）。
///
/// 前四种与第五种**不是同一类指标**：`Uncovered` 属于覆盖度，
/// 其余四种属于符合性。见 [`AnalysisOutcome::conformance_status`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisOutcome {
    /// 实际行为符合模型（`CONFORMANT`）。
    Conformant,
    /// 设计路径尚未被执行覆盖 —— **覆盖度**指标，符合性四态中无对应值。
    Uncovered,
    /// 发生了模型未定义的行为（`NON_CONFORMANT` 的一种）。
    Unexpected,
    /// 违反行为约束（`NON_CONFORMANT` 的一种）。
    Violated,
    /// 证据不足，无法判断（`INCONCLUSIVE`）。
    Inconclusive,
}

impl AnalysisOutcome {
    /// 全部五种结果（固定顺序）。
    pub fn all() -> [AnalysisOutcome; 5] {
        [
            AnalysisOutcome::Conformant,
            AnalysisOutcome::Uncovered,
            AnalysisOutcome::Unexpected,
            AnalysisOutcome::Violated,
            AnalysisOutcome::Inconclusive,
        ]
    }

    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            AnalysisOutcome::Conformant => "conformant",
            AnalysisOutcome::Uncovered => "uncovered",
            AnalysisOutcome::Unexpected => "unexpected",
            AnalysisOutcome::Violated => "violated",
            AnalysisOutcome::Inconclusive => "inconclusive",
        }
    }

    /// 由机器可读名称解析。
    pub fn parse(raw: &str) -> Option<Self> {
        Self::all().into_iter().find(|kind| kind.as_str() == raw)
    }

    /// 映射到符合性四态。
    ///
    /// `Uncovered` 返回 `None` —— 覆盖度不是符合性，
    /// 不得塞进 `ConformanceReport.status`（ABE-VIS-001 §7.1 硬约束）。
    pub fn conformance_status(self) -> Option<ConformanceStatus> {
        match self {
            AnalysisOutcome::Conformant => Some(ConformanceStatus::Conforming),
            AnalysisOutcome::Unexpected | AnalysisOutcome::Violated => {
                Some(ConformanceStatus::NonConforming)
            }
            AnalysisOutcome::Inconclusive => Some(ConformanceStatus::Inconclusive),
            AnalysisOutcome::Uncovered => None,
        }
    }

    /// 是否属于符合性判定（四态）而非覆盖度指标。
    pub fn is_conformance_outcome(self) -> bool {
        self.conformance_status().is_some()
    }
}

/// 单条分析事实。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisFinding {
    /// 结果类别。
    pub outcome: AnalysisOutcome,
    /// 事实主体（元素引用、事件标识或 `conformance:report`）。
    pub subject_ref: String,
    /// 人可读说明。
    pub detail: String,
    /// 关联的执行事件（可能为空：判定层面的事实不对应单个事件）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
}

/// 五种结果的计数。
///
/// `uncovered` 的计数来自 [`CoverageReport::uncovered_total`]：
/// 覆盖缺口只由覆盖度视图承载，不在 [`BehaviorAnalysis::findings`] 里重复一份。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutcomeCounts {
    /// `Conformant` 事实数。
    pub conformant: usize,
    /// 覆盖缺口数。
    pub uncovered: usize,
    /// `Unexpected` 事实数。
    pub unexpected: usize,
    /// `Violated` 事实数。
    pub violated: usize,
    /// `Inconclusive` 事实数。
    pub inconclusive: usize,
}

impl OutcomeCounts {
    /// 某结果的计数。
    pub fn of(&self, outcome: AnalysisOutcome) -> usize {
        match outcome {
            AnalysisOutcome::Conformant => self.conformant,
            AnalysisOutcome::Uncovered => self.uncovered,
            AnalysisOutcome::Unexpected => self.unexpected,
            AnalysisOutcome::Violated => self.violated,
            AnalysisOutcome::Inconclusive => self.inconclusive,
        }
    }

    /// 五类计数之和。
    pub fn total(&self) -> usize {
        self.conformant + self.uncovered + self.unexpected + self.violated + self.inconclusive
    }
}

/// 覆盖率指标种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageMetric {
    /// 状态覆盖率。
    States,
    /// 状态转换覆盖率（ABE-VIS-001 §3.5 的 `C_transition`）。
    Transitions,
    /// 动作覆盖率。
    Actions,
}

impl CoverageMetric {
    /// 全部指标（固定顺序）。
    pub fn all() -> [CoverageMetric; 3] {
        [
            CoverageMetric::States,
            CoverageMetric::Transitions,
            CoverageMetric::Actions,
        ]
    }

    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            CoverageMetric::States => "states",
            CoverageMetric::Transitions => "transitions",
            CoverageMetric::Actions => "actions",
        }
    }

    /// 由机器可读名称解析。
    pub fn parse(raw: &str) -> Option<Self> {
        Self::all()
            .into_iter()
            .find(|metric| metric.as_str() == raw)
    }
}

/// 一个未被覆盖的模型元素。
///
/// 这是 `Uncovered` 的**独立承载**：它只出现在覆盖度视图里，
/// 不会变成 `ConformanceReport.status` 的取值。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageGap {
    /// 所属指标。
    pub metric: CoverageMetric,
    /// IR 元素引用（`state:` / `transition:` / `action:`）。
    pub element_ref: String,
    /// 人可读说明。
    pub detail: String,
}

/// 单个指标的覆盖率。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageMetricReport {
    /// 指标。
    pub metric: CoverageMetric,
    /// 分母：IR 中该类型模型元素总数（`ABE-VIS-001 §3.5`）。
    pub model_element_total: usize,
    /// 分子：本次执行覆盖到的模型元素数。
    pub covered: usize,
    /// 覆盖率（基点：`7500` = 75.00%）。分母为 0 时无定义 → `None`。
    pub percent_basis_points: Option<u32>,
    /// 覆盖缺口（按元素引用排序）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncovered: Vec<CoverageGap>,
}

/// 覆盖率报告。
///
/// 三个指标各自带分母 / 分子 / 缺口，并声明计算口径与证据来源；
/// 覆盖率**不是**测试覆盖率，也不是「设计已验证」的替代品。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageReport {
    /// 来源 IR 包标识。
    pub source_ir_id: String,
    /// 来源 IR 摘要（分母来自这份 IR，可回溯核对）。
    pub source_ir_digest: String,
    /// 各指标覆盖情况（固定顺序）。
    pub metrics: Vec<CoverageMetricReport>,
    /// 分母口径（强制声明）。
    pub denominator_basis: String,
    /// 分子口径（统计范围）。
    pub counting_scope: String,
    /// 证据来源。
    pub evidence_source: String,
}

impl CoverageReport {
    /// 某指标的覆盖情况。
    pub fn metric(&self, metric: CoverageMetric) -> Option<&CoverageMetricReport> {
        self.metrics.iter().find(|report| report.metric == metric)
    }

    /// 覆盖缺口总数。
    pub fn uncovered_total(&self) -> usize {
        self.metrics
            .iter()
            .map(|report| report.uncovered.len())
            .sum()
    }

    /// 全部覆盖缺口（按指标顺序、元素引用排序）。
    pub fn uncovered_gaps(&self) -> impl Iterator<Item = &CoverageGap> {
        self.metrics
            .iter()
            .flat_map(|report| report.uncovered.iter())
    }
}

/// 设计模型与运行轨迹的对照（ABE-VIS-001 §7.2 第 1 类对比）。
///
/// 方向是「设计 → 实际」：设计元素是否被执行到；实际事件是否都能定位到设计元素。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignRuntimeComparison {
    /// 设计模型（IR 包）标识。
    pub design_model_id: String,
    /// 设计模型摘要。
    pub design_ir_digest: String,
    /// 实际执行标识。
    pub execution_id: String,
    /// 实际事件总数。
    pub runtime_events: usize,
    /// 至少有一个引用能在 IR 中定位的事件数。
    pub mapped_events: usize,
    /// 没有任何引用能在 IR 中定位的事件（按事件标识排序）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmapped_event_ids: Vec<String>,
    /// 事件引用到、但模型未定义的元素（按引用排序）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unexpected_element_refs: Vec<String>,
    /// 设计有、本次执行未覆盖的元素（与覆盖度缺口同源，按引用排序）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unexecuted_element_refs: Vec<String>,
    /// 本对照无法比较的维度（必填且非空）。
    pub known_semantic_losses: Vec<String>,
}

/// 一次执行的完整行为分析。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorAnalysis {
    /// 执行标识。
    pub execution_id: String,
    /// 分析规则集版本。
    pub rule_set_version: String,
    /// 既有符合性结论（原样搬运，不在此重算）。
    pub conformance_status: ConformanceStatus,
    /// 符合性事实（只有四种符合性结果；`Uncovered` 不在此处）。
    pub findings: Vec<AnalysisFinding>,
    /// 覆盖度（`Uncovered` 的独立承载）。
    pub coverage: CoverageReport,
    /// 设计 vs 运行对照。
    pub design_to_runtime: DesignRuntimeComparison,
}

impl BehaviorAnalysis {
    /// 五种结果的计数。
    pub fn outcome_counts(&self) -> OutcomeCounts {
        let mut counts = OutcomeCounts::default();
        for finding in &self.findings {
            match finding.outcome {
                AnalysisOutcome::Conformant => counts.conformant += 1,
                AnalysisOutcome::Unexpected => counts.unexpected += 1,
                AnalysisOutcome::Violated => counts.violated += 1,
                AnalysisOutcome::Inconclusive => counts.inconclusive += 1,
                AnalysisOutcome::Uncovered => {}
            }
        }
        counts.uncovered = self.coverage.uncovered_total();
        counts
    }

    /// 指定结果的计数。
    pub fn count(&self, outcome: AnalysisOutcome) -> usize {
        self.outcome_counts().of(outcome)
    }

    /// 指定结果的符合性事实（`Uncovered` 没有符合性事实，返回空）。
    pub fn findings_of(&self, outcome: AnalysisOutcome) -> Vec<&AnalysisFinding> {
        self.findings
            .iter()
            .filter(|finding| finding.outcome == outcome)
            .collect()
    }
}

// ---------------------------------------------------------------------------
// 分析主流程
// ---------------------------------------------------------------------------

/// 覆盖到的模型元素集合（元素引用文本）。
#[derive(Clone, Debug, Default)]
struct CoveredElements {
    states: BTreeSet<String>,
    transitions: BTreeSet<String>,
    actions: BTreeSet<String>,
}

impl CoveredElements {
    /// 全部元素引用（排序后）。
    fn all_refs(&self) -> Vec<String> {
        let mut refs: Vec<String> = self
            .states
            .iter()
            .chain(self.transitions.iter())
            .chain(self.actions.iter())
            .cloned()
            .collect();
        refs.sort();
        refs
    }
}

/// 事件级分析结果。
struct ExecutionFacts {
    covered: CoveredElements,
    findings: Vec<AnalysisFinding>,
    mapped_event_ids: Vec<String>,
    unmapped_event_ids: Vec<String>,
    unexpected_element_refs: BTreeSet<String>,
}

/// 分析一次执行（ABE-VIS-001 §9 Phase 4）。
///
/// 入参是 IR（设计模型）与既有时间线（实际行为 + 既有判定）；
/// 覆盖率的分子只来自实际事件，分母只来自 IR 模型元素。
pub fn analyze(ir: &CanonicalIrPackage, timeline: &ExecutionTimeline) -> BehaviorAnalysis {
    let facts = collect_facts(ir, timeline);
    let coverage = build_coverage(ir, &facts.covered);
    let design_to_runtime = build_comparison(ir, timeline, &facts, &coverage);

    let mut findings = facts.findings;
    // 违规事实：直接搬运既有判定的结构化分类（不重新判定）。
    let violated_event_ids: BTreeSet<String> = timeline
        .violations()
        .iter()
        .filter_map(|violation| violation.event_id.clone())
        .collect();
    for violation in timeline.violations() {
        findings.push(AnalysisFinding {
            outcome: AnalysisOutcome::Violated,
            subject_ref: violation
                .element_refs
                .first()
                .cloned()
                .or_else(|| violation.event_id.clone())
                .unwrap_or_else(|| format!("violation:{}", violation.kind.as_str())),
            detail: format!("{}: {}", violation.kind.as_str(), violation.description),
            event_id: violation.event_id.clone(),
        });
    }

    // 符合事实：事件可定位、且没有落在任何违规上。
    for event_id in &facts.mapped_event_ids {
        if violated_event_ids.contains(event_id) {
            continue;
        }
        findings.push(AnalysisFinding {
            outcome: AnalysisOutcome::Conformant,
            subject_ref: event_id.clone(),
            detail: "event is within the allowed behaviour and resolves to a design element"
                .to_string(),
            event_id: Some(event_id.clone()),
        });
    }

    // 证据 / 观测不足：结论不是「符合」，就必须把原因说出来。
    if timeline.status() != ConformanceStatus::Conforming {
        let codes: Vec<String> = timeline
            .diagnostics()
            .filter(|diagnostic| diagnostic.is_blocking())
            .map(|diagnostic| diagnostic.code.to_string())
            .collect();
        findings.push(AnalysisFinding {
            outcome: AnalysisOutcome::Inconclusive,
            subject_ref: "conformance:report".to_string(),
            detail: format!(
                "the conformance verdict is {} ({}) — behaviour cannot be judged conformant",
                timeline.status().as_str(),
                if codes.is_empty() {
                    "no blocking diagnostic recorded".to_string()
                } else {
                    codes.join(", ")
                }
            ),
            event_id: None,
        });
    }

    sort_findings(&mut findings);

    BehaviorAnalysis {
        execution_id: timeline.execution_id.clone(),
        rule_set_version: ANALYSIS_RULE_SET_VERSION.to_string(),
        conformance_status: timeline.status(),
        findings,
        coverage,
        design_to_runtime,
    }
}

fn sort_findings(findings: &mut [AnalysisFinding]) {
    findings.sort_by(|left, right| {
        left.outcome
            .cmp(&right.outcome)
            .then_with(|| left.subject_ref.cmp(&right.subject_ref))
            .then_with(|| left.event_id.cmp(&right.event_id))
            .then_with(|| left.detail.cmp(&right.detail))
    });
}

/// 遍历事件：收集覆盖元素、事件映射状态与逐事件事实。
fn collect_facts(ir: &CanonicalIrPackage, timeline: &ExecutionTimeline) -> ExecutionFacts {
    let mut facts = ExecutionFacts {
        covered: CoveredElements::default(),
        findings: Vec::new(),
        mapped_event_ids: Vec::new(),
        unmapped_event_ids: Vec::new(),
        unexpected_element_refs: BTreeSet::new(),
    };

    for entry in &timeline.entries {
        let event_id = entry.event_id().to_string();

        // 1. 引用解析：事件能否定位到设计元素。
        let mut resolvable_refs = 0usize;
        for reference in &entry.event.behavior_element_refs {
            if let Some(resolved) = reference_resolution(ir, reference) {
                if resolved {
                    resolvable_refs += 1;
                } else {
                    facts.unexpected_element_refs.insert(reference.clone());
                    facts.findings.push(AnalysisFinding {
                        outcome: AnalysisOutcome::Unexpected,
                        subject_ref: reference.clone(),
                        detail: "the event references an element the design model does not define"
                            .to_string(),
                        event_id: Some(event_id.clone()),
                    });
                }
            }
        }
        if resolvable_refs > 0 {
            facts.mapped_event_ids.push(event_id.clone());
        } else {
            facts.unmapped_event_ids.push(event_id.clone());
            facts.findings.push(AnalysisFinding {
                outcome: AnalysisOutcome::Inconclusive,
                subject_ref: event_id.clone(),
                detail: if entry.event.behavior_element_refs.is_empty() {
                    "event carries no element reference; it cannot be mapped to the design model"
                        .to_string()
                } else {
                    "none of the event's references resolves in the design model".to_string()
                },
                event_id: Some(event_id.clone()),
            });
        }

        // 2. 按事件种类收集覆盖元素与结构事实。
        match entry.kind() {
            RuntimeEventKind::StateTransition => {
                collect_transition(ir, entry, &mut facts, &event_id);
            }
            RuntimeEventKind::ToolCall | RuntimeEventKind::ActionDispatched => {
                collect_executed_action(ir, entry, &mut facts, &event_id);
            }
            RuntimeEventKind::ActionRejected => {
                collect_rejected_action(ir, entry, &mut facts, &event_id);
            }
            _ => {}
        }
    }

    facts
}

/// `state:<id>` / `transition:<id>` / `action:<id>` 等元素引用是否能在 IR 中解析。
///
/// 返回 `None` 表示该引用不是元素引用（例如 `rejection:`、`rejection_detail:`），
/// 不参与「事件能否定位到设计元素」的判定。
fn reference_resolution(ir: &CanonicalIrPackage, reference: &str) -> Option<bool> {
    let element = abe_ir::ElementRef::parse(reference);
    element.kind().map(|_| ir.contains_element(&element))
}

fn collect_transition(
    ir: &CanonicalIrPackage,
    entry: &TimelineEntry,
    facts: &mut ExecutionFacts,
    event_id: &str,
) {
    let source = entry
        .event
        .source_state
        .as_ref()
        .map(|state| state.as_str());
    let target = entry
        .event
        .target_state
        .as_ref()
        .map(|state| state.as_str());

    for state in [source, target].into_iter().flatten() {
        let reference = format!("state:{state}");
        if ir.state(state).is_some() {
            facts.covered.states.insert(reference);
        } else {
            facts.unexpected_element_refs.insert(reference.clone());
            facts.findings.push(AnalysisFinding {
                outcome: AnalysisOutcome::Unexpected,
                subject_ref: reference,
                detail: format!(
                    "the runtime entered or left state `{state}` which the design model does not define"
                ),
                event_id: Some(event_id.to_string()),
            });
        }
    }

    let references: Vec<&str> = entry
        .event
        .behavior_element_refs
        .iter()
        .filter_map(|reference| reference.strip_prefix("transition:"))
        .collect();

    if !references.is_empty() {
        for id in references {
            let reference = format!("transition:{id}");
            match ir
                .transitions
                .iter()
                .find(|transition| transition.transition_id.as_str() == id)
            {
                Some(transition) => {
                    if transition_states_match(transition, source, target) {
                        facts.covered.transitions.insert(reference);
                    } else {
                        facts.findings.push(AnalysisFinding {
                            outcome: AnalysisOutcome::Inconclusive,
                            subject_ref: reference,
                            detail: format!(
                                "the event references transition `{id}` but its states ({} -> {}) \
                                 differ from the model ({} -> {}) — coverage cannot be established",
                                source.unwrap_or("?"),
                                target.unwrap_or("?"),
                                transition.source_state.as_str(),
                                transition.target_state.as_str()
                            ),
                            event_id: Some(event_id.to_string()),
                        });
                    }
                }
                None => {
                    facts.unexpected_element_refs.insert(reference.clone());
                    facts.findings.push(AnalysisFinding {
                        outcome: AnalysisOutcome::Unexpected,
                        subject_ref: reference,
                        detail: format!(
                            "the event references transition `{id}` which the design model does not define"
                        ),
                        event_id: Some(event_id.to_string()),
                    });
                }
            }
        }
        return;
    }

    // 没有显式引用时按 (source, target) 反查：唯一匹配才算覆盖，歧义不猜。
    let (Some(source), Some(target)) = (source, target) else {
        return;
    };
    let matches: Vec<&BehaviorTransition> = ir
        .transitions
        .iter()
        .filter(|transition| {
            transition.source_state.as_str() == source && transition.target_state.as_str() == target
        })
        .collect();
    match matches.len() {
        1 => {
            facts
                .covered
                .transitions
                .insert(format!("transition:{}", matches[0].transition_id.as_str()));
        }
        0 => {
            let reference = format!("transition:{source}->{target}");
            facts.unexpected_element_refs.insert(reference.clone());
            facts.findings.push(AnalysisFinding {
                outcome: AnalysisOutcome::Unexpected,
                subject_ref: reference,
                detail: format!(
                    "the runtime executed `{source}` -> `{target}` which the design model does not define"
                ),
                event_id: Some(event_id.to_string()),
            });
        }
        count => {
            facts.findings.push(AnalysisFinding {
                outcome: AnalysisOutcome::Inconclusive,
                subject_ref: format!("transition:{source}->{target}"),
                detail: format!(
                    "{count} model transitions share the pair `{source}` -> `{target}`; attach a \
                     `transition:<id>` reference to decide which one was executed"
                ),
                event_id: Some(event_id.to_string()),
            });
        }
    }
}

fn transition_states_match(
    transition: &BehaviorTransition,
    source: Option<&str>,
    target: Option<&str>,
) -> bool {
    match (source, target) {
        (Some(source), Some(target)) => {
            transition.source_state.as_str() == source && transition.target_state.as_str() == target
        }
        // 事件没有带状态时，引用本身就是唯一的覆盖证据。
        _ => true,
    }
}

fn collect_executed_action(
    ir: &CanonicalIrPackage,
    entry: &TimelineEntry,
    facts: &mut ExecutionFacts,
    event_id: &str,
) {
    let Some(action) = entry.event.action_id.as_ref() else {
        return;
    };
    let reference = format!("action:{}", action.as_str());
    if ir.action(action.as_str()).is_some() {
        facts.covered.actions.insert(reference);
    } else {
        facts.unexpected_element_refs.insert(reference.clone());
        facts.findings.push(AnalysisFinding {
            outcome: AnalysisOutcome::Unexpected,
            subject_ref: reference,
            detail: format!(
                "the runtime executed action `{}` which the design model does not define",
                action.as_str()
            ),
            event_id: Some(event_id.to_string()),
        });
    }
}

/// 被拒绝的派发是**尝试**而不是执行：不给覆盖度加分，只在模型未定义该动作时记为 Unexpected。
fn collect_rejected_action(
    ir: &CanonicalIrPackage,
    entry: &TimelineEntry,
    facts: &mut ExecutionFacts,
    event_id: &str,
) {
    let Some(action) = entry.event.action_id.as_ref() else {
        return;
    };
    if ir.action(action.as_str()).is_some() {
        return;
    }
    let reference = format!("action:{}", action.as_str());
    facts.unexpected_element_refs.insert(reference.clone());
    facts.findings.push(AnalysisFinding {
        outcome: AnalysisOutcome::Unexpected,
        subject_ref: reference,
        detail: format!(
            "the runtime attempted action `{}` which the design model does not define (rejected, \
             so it is not counted as executed)",
            action.as_str()
        ),
        event_id: Some(event_id.to_string()),
    });
}

fn build_coverage(ir: &CanonicalIrPackage, covered: &CoveredElements) -> CoverageReport {
    let states = metric_report(
        CoverageMetric::States,
        ir.states.iter().map(|state| {
            (
                format!("state:{}", state.state_id.as_str()),
                format!("state `{}` was never reached", state.state_id.as_str()),
            )
        }),
        &covered.states,
    );
    let transitions = metric_report(
        CoverageMetric::Transitions,
        ir.transitions.iter().map(|transition| {
            (
                format!("transition:{}", transition.transition_id.as_str()),
                format!(
                    "transition `{}` ({} -> {}) was never executed",
                    transition.transition_id.as_str(),
                    transition.source_state.as_str(),
                    transition.target_state.as_str()
                ),
            )
        }),
        &covered.transitions,
    );
    let actions = metric_report(
        CoverageMetric::Actions,
        ir.actions.iter().map(|action| {
            (
                format!("action:{}", action.action_id.as_str()),
                format!("action `{}` was never executed", action.action_id.as_str()),
            )
        }),
        &covered.actions,
    );

    CoverageReport {
        source_ir_id: ir.package_id.as_str().to_string(),
        source_ir_digest: ir.digest().as_str().to_string(),
        metrics: vec![states, transitions, actions],
        denominator_basis: DENOMINATOR_BASIS.to_string(),
        counting_scope: COUNTING_SCOPE.to_string(),
        evidence_source: COVERAGE_EVIDENCE_SOURCE.to_string(),
    }
}

fn metric_report(
    metric: CoverageMetric,
    elements: impl Iterator<Item = (String, String)>,
    covered: &BTreeSet<String>,
) -> CoverageMetricReport {
    let mut total = 0usize;
    let mut covered_count = 0usize;
    let mut gaps = Vec::new();
    for (element_ref, detail) in elements {
        total += 1;
        if covered.contains(&element_ref) {
            covered_count += 1;
        } else {
            gaps.push(CoverageGap {
                metric,
                element_ref,
                detail,
            });
        }
    }
    gaps.sort_by(|left, right| left.element_ref.cmp(&right.element_ref));
    CoverageMetricReport {
        metric,
        model_element_total: total,
        covered: covered_count,
        percent_basis_points: percent_basis_points(covered_count, total),
        uncovered: gaps,
    }
}

/// 覆盖率（基点，向下取整）。分母为 0 时比率无定义。
fn percent_basis_points(covered: usize, total: usize) -> Option<u32> {
    if total == 0 {
        return None;
    }
    u32::try_from(covered.saturating_mul(10_000) / total).ok()
}

fn build_comparison(
    ir: &CanonicalIrPackage,
    timeline: &ExecutionTimeline,
    facts: &ExecutionFacts,
    coverage: &CoverageReport,
) -> DesignRuntimeComparison {
    let mut unmapped = facts.unmapped_event_ids.clone();
    unmapped.sort();
    let mut unexpected: Vec<String> = facts.unexpected_element_refs.iter().cloned().collect();
    unexpected.sort();
    let mut unexecuted: Vec<String> = coverage
        .uncovered_gaps()
        .map(|gap| gap.element_ref.clone())
        .collect();
    unexecuted.sort();
    unexecuted.dedup();

    DesignRuntimeComparison {
        design_model_id: ir.package_id.as_str().to_string(),
        design_ir_digest: ir.digest().as_str().to_string(),
        execution_id: timeline.execution_id.clone(),
        runtime_events: timeline.entries.len(),
        mapped_events: facts.mapped_event_ids.len(),
        unmapped_event_ids: unmapped,
        unexpected_element_refs: unexpected,
        unexecuted_element_refs: unexecuted,
        known_semantic_losses: vec![
            "only states, transitions and actions have a runtime event projection; requirements, \
             goals, tasks, interactions, workflows, messages and constraints cannot be covered by \
             RuntimeEvent"
                .to_string(),
            "the event stream carries no tool inputs or outputs, so behaviour inside a tool is \
             invisible to this comparison"
                .to_string(),
            "coverage of model elements is not test coverage: a percentage here describes one \
             execution, not the assertions of a test suite"
                .to_string(),
        ],
    }
}

// ---------------------------------------------------------------------------
// 行为回归与偏差分析（ABE-VIS-001 §7.2 第 3 类对比）
// ---------------------------------------------------------------------------

/// 回归结论。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegressionVerdict {
    /// 未观察到回归（覆盖未丢失、无新增违规）。**不**等价于「符合」。
    NoRegression,
    /// 出现回归：覆盖丢失或新增违规。
    Regression,
    /// 两次执行不可比（缺事件）。
    NotComparable,
}

impl RegressionVerdict {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            RegressionVerdict::NoRegression => "no_regression",
            RegressionVerdict::Regression => "regression",
            RegressionVerdict::NotComparable => "not_comparable",
        }
    }
}

/// 两次执行的行为回归与偏差分析。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegressionReport {
    /// 基线执行。
    pub baseline_execution_id: String,
    /// 当前执行。
    pub current_execution_id: String,
    /// 两次执行是否可比。
    pub comparable: bool,
    /// 不可比的原因。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_comparable_reason: Option<String>,
    /// 当前新覆盖的模型元素（基线未覆盖）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub newly_covered: Vec<String>,
    /// 基线覆盖、当前未覆盖的模型元素（覆盖回归）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost_coverage: Vec<String>,
    /// 当前新增的违规（按签名排序）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_violations: Vec<String>,
    /// 基线有、当前没有的违规（按签名排序）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resolved_violations: Vec<String>,
    /// 结论。
    pub verdict: RegressionVerdict,
    /// 结论的适用边界（必填且非空）。
    pub known_semantic_losses: Vec<String>,
}

impl RegressionReport {
    /// 是否观察到回归。
    pub fn is_regression(&self) -> bool {
        self.verdict == RegressionVerdict::Regression
    }
}

/// 比较两次执行（同一份设计模型）。
///
/// 判定口径：覆盖丢失或新增违规即为回归。两次执行缺事件时结论是
/// `NotComparable` —— 不得把「没有可比数据」当成「没有回归」。
pub fn compare_executions(
    ir: &CanonicalIrPackage,
    baseline: &ExecutionTimeline,
    current: &ExecutionTimeline,
) -> RegressionReport {
    let baseline_facts = collect_facts(ir, baseline);
    let current_facts = collect_facts(ir, current);

    let baseline_covered: BTreeSet<String> =
        baseline_facts.covered.all_refs().into_iter().collect();
    let current_covered: BTreeSet<String> = current_facts.covered.all_refs().into_iter().collect();

    let newly_covered: Vec<String> = current_covered
        .difference(&baseline_covered)
        .cloned()
        .collect();
    let lost_coverage: Vec<String> = baseline_covered
        .difference(&current_covered)
        .cloned()
        .collect();

    let baseline_violations: BTreeSet<String> = violation_signatures(baseline);
    let current_violations: BTreeSet<String> = violation_signatures(current);
    let new_violations: Vec<String> = current_violations
        .difference(&baseline_violations)
        .cloned()
        .collect();
    let resolved_violations: Vec<String> = baseline_violations
        .difference(&current_violations)
        .cloned()
        .collect();

    let comparable = !baseline.entries.is_empty() && !current.entries.is_empty();
    let not_comparable_reason = if comparable {
        None
    } else if baseline.entries.is_empty() && current.entries.is_empty() {
        Some("neither execution carries runtime events".to_string())
    } else if baseline.entries.is_empty() {
        Some("the baseline execution carries no runtime events".to_string())
    } else {
        Some("the current execution carries no runtime events".to_string())
    };

    let verdict = if !comparable {
        RegressionVerdict::NotComparable
    } else if !lost_coverage.is_empty() || !new_violations.is_empty() {
        RegressionVerdict::Regression
    } else {
        RegressionVerdict::NoRegression
    };

    RegressionReport {
        baseline_execution_id: baseline.execution_id.clone(),
        current_execution_id: current.execution_id.clone(),
        comparable,
        not_comparable_reason,
        newly_covered,
        lost_coverage,
        new_violations,
        resolved_violations,
        verdict,
        known_semantic_losses: vec![
            "the comparison covers states, transitions and actions only; other model element kinds \
             have no runtime projection"
                .to_string(),
            "violations are compared by their exact recorded signature: a reworded violation of the \
             same class appears as one resolved plus one new violation"
                .to_string(),
            "no_regression means neither coverage was lost nor a violation was added — it does not \
             mean the current execution is conformant (read the conformance status separately)"
                .to_string(),
        ],
    }
}

fn violation_signatures(timeline: &ExecutionTimeline) -> BTreeSet<String> {
    timeline
        .violations()
        .iter()
        .map(|violation| {
            format!(
                "{}|{}|{}",
                violation.kind.as_str(),
                violation.event_id.clone().unwrap_or_default(),
                violation.description
            )
        })
        .collect()
}

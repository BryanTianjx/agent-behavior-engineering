//! Assurance 证据视图（ABE-VIS-001 §3.5、§9 Phase 4）。
//!
//! 该视图回答一个问题：**当前执行到底有多少可信证据支撑？**
//! 因此它把证据要求、证据信封、形式化验证结果和符合性结论放在同一页，
//! 并给出一个**不得被过度解读**的结论：
//!
//! - 只有「契约要求的证据全部满足 + 存在可复现的形式化验证结论且全部通过 +
//!   证据载荷已重算摘要 + 符合性结论为 `CONFORMANT`」才可能 `Supported`；
//! - `UNKNOWN` / `TIMEOUT` / `TOOL_ERROR` / `UNSUPPORTED` **一律不是通过**
//!   （ABE-ENG-001 §8.3）—— 它们只能让结论停在 [`AssuranceConclusion::InsufficientEvidence`]；
//! - 出现反例或 `NON_CONFORMANT` → [`AssuranceConclusion::Contradicted`]。
//!
//! 「模型生成成功」不在本视图的入参里：视图只吃 `VerificationReport`
//! （含 `input_digest` / 假设 / 模型边界 / 资源限制），凭 `has_reproducible_evidence`
//! 判定该结论是否**可复现**。生成成功但未经工具验证的模型，没有报告，也就没有通过。

use serde::{Deserialize, Serialize};

use abe_contract::RuntimeContract;
use abe_evidence::{EvidenceEnvelope, EvidenceRequirementBinding};
use abe_model::verifier::{VerificationOutcome, VerificationReport};

use crate::events::RuntimeEventKind;
use crate::report::ConformanceStatus;
use crate::trace::ExecutionTimeline;

/// Assurance 视图规则集版本。
pub const ASSURANCE_VIEW_RULE_SET_VERSION: &str = "0.1.0";

/// 可信保证结论。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssuranceConclusion {
    /// 证据齐备且验证通过。**不是**「运行时一定正确」的同义词。
    Supported,
    /// 存在反例或不符合：证据与行为相矛盾。
    Contradicted,
    /// 证据不足：无法判断（默认落点，缺证据时不得升级为 `Supported`）。
    InsufficientEvidence,
}

impl AssuranceConclusion {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            AssuranceConclusion::Supported => "supported",
            AssuranceConclusion::Contradicted => "contradicted",
            AssuranceConclusion::InsufficientEvidence => "insufficient_evidence",
        }
    }

    /// 是否可以读作「已获得保证」。
    pub fn is_supported(&self) -> bool {
        *self == AssuranceConclusion::Supported
    }
}

/// 证据要求的满足情况。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssuranceRequirementStatus {
    /// 证据要求标识。
    pub requirement_id: String,
    /// 证据类型。
    pub evidence_type: String,
    /// 要求的信任等级。
    pub trust_level: String,
    /// 是否为完成所必需。
    pub required_for_completion: bool,
    /// 是否被某条证据满足（绑定口径与符合性判定一致）。
    pub satisfied: bool,
    /// 不满足的原因（缺失维度）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// 一条证据的呈现。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssuranceEvidenceItem {
    /// 证据标识。
    pub evidence_id: String,
    /// 证据类型。
    pub evidence_type: String,
    /// 生产者。
    pub producer: String,
    /// 生产者类别。
    pub producer_kind: String,
    /// 来源引用。
    pub source_ref: String,
    /// 信任等级（由策略决定的生效值）。
    pub trust_level: String,
    /// 验证状态。
    pub verification_status: String,
    /// 是否重算过载荷摘要（未提供载荷时为 `false`，此时完整性**未**校验）。
    pub integrity_reverified: bool,
    /// 关联的执行事件（按工具调用标识关联，按事件标识排序）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_events: Vec<String>,
    /// 工具调用标识。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

/// 一条形式化验证结论。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormalCheckResult {
    /// 性质标识。
    pub property_id: String,
    /// 结论取值（`VERIFIED` / `COUNTEREXAMPLE_FOUND` / `UNKNOWN` / `TIMEOUT` /
    /// `TOOL_ERROR` / `UNSUPPORTED`）。
    pub outcome: String,
    /// 结论是否可读作通过（**只有** `VERIFIED` 为真）。
    pub passed: bool,
    /// 报告是否具备可复现证据（工具版本、输入摘要、假设、模型边界、资源限制）。
    pub reproducible_evidence: bool,
    /// 工具版本。
    pub tool_version: String,
    /// 假设（结论的适用前提）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// 模型边界。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_boundary: Option<String>,
    /// 被检查输入的摘要（证明「检查的是什么」，不承载结论）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_digest: Option<String>,
    /// 来源 IR 摘要。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ir_digest: Option<String>,
    /// 投影被省略的语义维度（随结论一起披露）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_semantics: Vec<String>,
}

impl FormalCheckResult {
    /// 由验证报告投影；结论与「是否通过」都原样取自报告，不重新判定。
    pub fn from_report(report: &VerificationReport) -> Self {
        Self {
            property_id: report.property_id.clone(),
            outcome: outcome_name(report.outcome).to_string(),
            passed: report.outcome.is_verified(),
            reproducible_evidence: report.has_reproducible_evidence(),
            tool_version: report.tool_version.clone(),
            assumptions: report.assumptions.clone(),
            model_boundary: report.model_boundary.clone(),
            input_digest: report
                .input_digest
                .as_ref()
                .map(|digest| digest.as_str().to_string()),
            source_ir_digest: report
                .source_ir_digest
                .as_ref()
                .map(|digest| digest.as_str().to_string()),
            omitted_semantics: report.omitted_semantics.clone(),
        }
    }
}

/// Assurance 视图。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssuranceView {
    /// 执行标识。
    pub execution_id: String,
    /// 规则集版本。
    pub rule_set_version: String,
    /// 既有符合性结论（原样搬运）。
    pub conformance_status: ConformanceStatus,
    /// 证据要求满足情况（按要求标识排序）。
    pub requirements: Vec<AssuranceRequirementStatus>,
    /// 证据（按证据标识排序）。
    pub evidence: Vec<AssuranceEvidenceItem>,
    /// 形式化验证结论（按性质标识排序）。
    pub formal_checks: Vec<FormalCheckResult>,
    /// 结论。
    pub conclusion: AssuranceConclusion,
    /// 结论理由（矛盾项与证据缺口分开列，均为非空时的真实原因）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contradictions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_gaps: Vec<String>,
    /// 无法表达的语义（必填且非空）。
    pub known_semantic_losses: Vec<String>,
}

/// Assurance 视图的输入。
pub struct AssuranceInputs<'a> {
    /// 契约（证据要求来源）。
    pub contract: &'a RuntimeContract,
    /// 执行时间线（既有符合性结论来源）。
    pub timeline: &'a ExecutionTimeline,
    /// 证据信封。
    pub evidence: &'a [EvidenceEnvelope],
    /// 形式化验证报告（缺省为空表示「没有验证结论」，不是「验证通过」）。
    pub formal_reports: &'a [VerificationReport],
    /// 是否提供了证据载荷（决定 `integrity_digest` 是否真的被重算）。
    pub payloads_supplied: bool,
}

/// 构造 Assurance 视图。
pub fn assurance_view(inputs: AssuranceInputs<'_>) -> AssuranceView {
    let mut requirements: Vec<AssuranceRequirementStatus> = inputs
        .contract
        .evidence_requirements
        .iter()
        .map(|requirement| {
            let binding = EvidenceRequirementBinding {
                evidence_type: requirement.evidence_type.as_str(),
                trust_level: requirement.trust_level.as_str(),
                producer_kind: requirement.producer_kind.as_deref(),
                source: requirement.source.as_str(),
            };
            let satisfied = inputs
                .evidence
                .iter()
                .any(|envelope| binding.is_satisfied_by(envelope));
            AssuranceRequirementStatus {
                requirement_id: requirement.evidence_requirement_id.as_str().to_string(),
                evidence_type: requirement.evidence_type.clone(),
                trust_level: requirement.trust_level.clone(),
                required_for_completion: requirement.required_for_completion,
                satisfied,
                detail: if satisfied {
                    None
                } else {
                    Some(requirement_gap_detail(&binding, inputs.evidence))
                },
            }
        })
        .collect();
    requirements.sort_by(|left, right| left.requirement_id.cmp(&right.requirement_id));

    let mut evidence: Vec<AssuranceEvidenceItem> = inputs
        .evidence
        .iter()
        .map(|envelope| evidence_item(inputs.timeline, envelope, inputs.payloads_supplied))
        .collect();
    evidence.sort_by(|left, right| left.evidence_id.cmp(&right.evidence_id));

    let mut formal_checks: Vec<FormalCheckResult> = inputs
        .formal_reports
        .iter()
        .map(FormalCheckResult::from_report)
        .collect();
    formal_checks.sort_by(|left, right| left.property_id.cmp(&right.property_id));

    let mut contradictions = Vec::new();
    let mut evidence_gaps = Vec::new();
    let status = inputs.timeline.status();

    if status == ConformanceStatus::NonConforming {
        contradictions.push(
            "the conformance verdict is NON_CONFORMANT: observed behaviour violates the contract"
                .to_string(),
        );
    } else if status != ConformanceStatus::Conforming {
        evidence_gaps.push(format!(
            "the conformance verdict is {} — observation or evidence is incomplete",
            status.as_str()
        ));
    }

    for check in &formal_checks {
        if check.outcome == outcome_name(VerificationOutcome::CounterexampleFound) {
            contradictions.push(format!(
                "formal property `{}` has a counterexample",
                check.property_id
            ));
        } else if !check.passed {
            evidence_gaps.push(format!(
                "formal property `{}` reports {} — not a pass",
                check.property_id, check.outcome
            ));
        } else if !check.reproducible_evidence {
            evidence_gaps.push(format!(
                "formal property `{}` is VERIFIED but its report lacks reproducible evidence \
                 (tool version, input digest, assumptions, model boundary or resource limits)",
                check.property_id
            ));
        }
    }
    if formal_checks.is_empty() {
        evidence_gaps.push(
            "no formal verification report supplied — model checking result is unknown, not passed"
                .to_string(),
        );
    }

    for requirement in requirements.iter().filter(|item| !item.satisfied) {
        evidence_gaps.push(format!(
            "evidence requirement `{}` is not satisfied{}",
            requirement.requirement_id,
            requirement
                .detail
                .as_deref()
                .map(|detail| format!(": {detail}"))
                .unwrap_or_default()
        ));
    }

    if inputs.evidence.is_empty() {
        evidence_gaps.push("no evidence envelope supplied".to_string());
    }
    if !inputs.payloads_supplied {
        evidence_gaps.push(
            "evidence payloads were not supplied, so no integrity_digest was re-verified"
                .to_string(),
        );
    }

    let conclusion = if !contradictions.is_empty() {
        AssuranceConclusion::Contradicted
    } else if evidence_gaps.is_empty()
        && status == ConformanceStatus::Conforming
        && !formal_checks.is_empty()
        && !evidence.is_empty()
    {
        AssuranceConclusion::Supported
    } else {
        AssuranceConclusion::InsufficientEvidence
    };

    AssuranceView {
        execution_id: inputs.timeline.execution_id.clone(),
        rule_set_version: ASSURANCE_VIEW_RULE_SET_VERSION.to_string(),
        conformance_status: status,
        requirements,
        evidence,
        formal_checks,
        conclusion,
        contradictions,
        evidence_gaps,
        known_semantic_losses: vec![
            "assurance evidence is only as complete as what the collector persisted: a requirement \
             satisfied here is satisfied by an envelope, not re-observed by this view".to_string(),
            "formal conclusions are projected from VerificationReport; this view never re-runs the \
             external tool, so a stale report still looks VERIFIED".to_string(),
            "supported means the collected evidence and the supplied verification reports agree — \
             it is not a claim that the runtime behaviour is correct in all executions".to_string(),
        ],
    }
}

fn evidence_item(
    timeline: &ExecutionTimeline,
    envelope: &EvidenceEnvelope,
    payloads_supplied: bool,
) -> AssuranceEvidenceItem {
    let tool_call_id = envelope
        .tool_call_id
        .as_ref()
        .map(|id| id.as_str().to_string());
    let mut linked_events: Vec<String> = timeline
        .entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.kind(),
                RuntimeEventKind::ToolCall | RuntimeEventKind::ActionDispatched
            )
        })
        .filter(
            |entry| match (&entry.event.tool_call_id, &envelope.tool_call_id) {
                (Some(event_call), Some(evidence_call)) => event_call == evidence_call,
                _ => false,
            },
        )
        .map(|entry| entry.event_id().to_string())
        .collect();
    linked_events.sort();

    AssuranceEvidenceItem {
        evidence_id: envelope.evidence_id.as_str().to_string(),
        evidence_type: envelope.evidence_type.as_str().to_string(),
        producer: envelope.producer.clone(),
        producer_kind: envelope.producer_kind.as_str().to_string(),
        source_ref: envelope.source_ref.clone(),
        trust_level: envelope.trust_level.as_str().to_string(),
        verification_status: verification_status_name(envelope.verification_status).to_string(),
        integrity_reverified: payloads_supplied && !envelope.payload_ref.trim().is_empty(),
        linked_events,
        tool_call_id,
    }
}

/// 验证状态的规范名称（与序列化名称一致）。
///
/// `VerificationStatus` 自身没有 `as_str()`；这里穷举匹配，
/// 新增变体会在编译期强制本处更新，避免名称静默漂移。
fn verification_status_name(status: abe_evidence::VerificationStatus) -> &'static str {
    use abe_evidence::VerificationStatus;
    match status {
        VerificationStatus::Unverified => "unverified",
        VerificationStatus::Verified => "verified",
        VerificationStatus::Failed => "failed",
        VerificationStatus::Inconclusive => "inconclusive",
    }
}

fn requirement_gap_detail(
    binding: &EvidenceRequirementBinding<'_>,
    evidence: &[EvidenceEnvelope],
) -> String {
    if let Some(gap) = binding.requirement_gap() {
        return format!(
            "the requirement itself is unsatisfiable (dimension `{}`)",
            gap.dimension()
        );
    }
    let nearest = evidence
        .iter()
        .find(|envelope| binding.evidence_type_matches(envelope));
    match nearest {
        Some(candidate) => match binding.gap(candidate) {
            Some(gap) => format!(
                "no envelope satisfies the binding; nearest candidate `{}` misses `{}`",
                candidate.evidence_id,
                gap.dimension()
            ),
            None => "no envelope satisfies the binding".to_string(),
        },
        None => format!(
            "no envelope carries evidence_type `{}` (producer_kind `{}`, source `{}`)",
            binding.evidence_type,
            binding.producer_kind.unwrap_or_default().trim(),
            binding.source.trim()
        ),
    }
}

/// 结论的规范名称（与 `VerificationOutcome` 的序列化名称一致）。
fn outcome_name(outcome: VerificationOutcome) -> &'static str {
    match outcome {
        VerificationOutcome::Verified => "VERIFIED",
        VerificationOutcome::CounterexampleFound => "COUNTEREXAMPLE_FOUND",
        VerificationOutcome::Unknown => "UNKNOWN",
        VerificationOutcome::Timeout => "TIMEOUT",
        VerificationOutcome::ToolError => "TOOL_ERROR",
        VerificationOutcome::Unsupported => "UNSUPPORTED",
    }
}

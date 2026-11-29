//! 符合性报告。

use serde::{Deserialize, Serialize};

use abe_contract::RuntimeContract;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_evidence::{EvidenceEnvelope, TrustPolicy};

use crate::events::{RuntimeEvent, RuntimeEventKind};
use crate::timeline;

/// 事件乱序（含不可解析的时间戳）：无法建立可信时间序。
const CONF_OUT_OF_ORDER: u16 = 13;
/// 事件缺失：轨迹中出现「从未被到达的状态作为转换源」。
const CONF_MISSING_EVENT: u16 = 14;
/// 时钟偏差：证据与对应事件的观测时间相差超过容差。
const CONF_CLOCK_SKEW: u16 = 15;
/// 证据伪造：载荷摘要与声明的 `integrity_digest` 不一致（或载荷不可得）。
const CONF_FORGED_DIGEST: u16 = 16;
/// 证据伪造：`trust_level` 越过该条证据的策略值（`TrustPolicy::evaluate`）。
const CONF_TRUST_ESCALATION: u16 = 17;

/// 默认的时钟偏差容差（秒）。
///
/// 同一执行内，证据与对应事件的观测时间本应接近；超过该容差说明两者的
/// 时钟基不同（或其中一方的时间戳不可信）。
pub const DEFAULT_CLOCK_SKEW_TOLERANCE_SECONDS: u64 = 300;

/// 证据载荷仓库：把 `payload_ref` 解析为实际载荷字节。
///
/// `integrity_digest` 只能通过重算载荷摘要来校验，因此该仓库是
/// 「证据完整性闭环」的输入。未提供仓库时不得声称完整性已校验。
pub trait PayloadRepository {
    /// 读取 `payload_ref` 指向的载荷。返回 `None` 表示载荷不可得。
    fn payload(&self, payload_ref: &str) -> Option<Vec<u8>>;
}

/// 符合性结论。
///
/// 序列化名称遵循权威文档（ABE-ADR-011、`docs/guides/getting-started.md` §7）的
/// 四态写法 `CONFORMANT` / `NON_CONFORMANT` / `PARTIAL` / `INCONCLUSIVE`；
/// 不能用 `SCREAMING_SNAKE_CASE` 直接推导 —— 那会把 `Conforming` 写成
/// `CONFORMING`，与规范名称不一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConformanceStatus {
    /// 完全符合。
    #[serde(rename = "CONFORMANT")]
    Conforming,
    /// 不符合。
    #[serde(rename = "NON_CONFORMANT")]
    NonConforming,
    /// 部分符合（可观测性不足）。
    #[serde(rename = "PARTIAL")]
    Partial,
    /// 无法判定。
    #[serde(rename = "INCONCLUSIVE")]
    Inconclusive,
}

impl ConformanceStatus {
    /// 规范四态名称（与序列化名称一致）。
    pub fn as_str(&self) -> &'static str {
        match self {
            ConformanceStatus::Conforming => "CONFORMANT",
            ConformanceStatus::NonConforming => "NON_CONFORMANT",
            ConformanceStatus::Partial => "PARTIAL",
            ConformanceStatus::Inconclusive => "INCONCLUSIVE",
        }
    }

    /// 全部四态（固定顺序）。
    pub fn all() -> [ConformanceStatus; 4] {
        [
            ConformanceStatus::Conforming,
            ConformanceStatus::NonConforming,
            ConformanceStatus::Partial,
            ConformanceStatus::Inconclusive,
        ]
    }
}

/// 违规类别。
///
/// 判定结论（四态）由 [`ConformanceEngine`] 独立给出；本字段只给**结构化分类**，
/// 让下游视图（安全视图、行为分析）不必解析 `description` 文本 —— 文本会随措辞
/// 变化，分类不应随之漂移。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViolationKind {
    /// 实际执行的转换不被契约允许。
    UnauthorizedTransition,
    /// 实际派发的动作不在契约允许列表中。
    UnauthorizedAction,
    /// 状态转换事件缺源 / 目标状态，无法判定合法性。
    MalformedTransitionEvent,
    /// 证据声明的信任等级越过策略上界。
    TrustEscalation,
    /// 证据载荷与声明的 `integrity_digest` 不符（或载荷不可得）。
    PayloadIntegrity,
}

impl ViolationKind {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            ViolationKind::UnauthorizedTransition => "unauthorized_transition",
            ViolationKind::UnauthorizedAction => "unauthorized_action",
            ViolationKind::MalformedTransitionEvent => "malformed_transition_event",
            ViolationKind::TrustEscalation => "trust_escalation",
            ViolationKind::PayloadIntegrity => "payload_integrity",
        }
    }
}

/// 违规记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
    /// 违规类别。
    pub kind: ViolationKind,
    /// 违规描述。
    pub description: String,
    /// 关联事件。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    /// 关联的 IR 元素。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub element_refs: Vec<String>,
}

/// 符合性报告。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConformanceReport {
    /// 结论。
    pub status: ConformanceStatus,
    /// 违规。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub violations: Vec<Violation>,
    /// 诊断。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// 检查的事件数量。
    pub checked_events: usize,
    /// 检查的证据数量。
    pub checked_evidence: usize,
    /// 评估的保证等级说明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assurance_note: Option<String>,
}

/// 符合性引擎。
///
/// 判定规则（ABE-ENG-001 §12.4）：
/// - 出现禁止行为 / 非法转换 / 证据伪造 → `NON_CONFORMANT`；
/// - 缺少强制证据、无法建立时间序、事件缺失、时钟偏差、事件无法关联 IR 元素
///   → 不得判定为完全符合（`PARTIAL`）；
/// - 信息不足时 `INCONCLUSIVE`。
///
/// 负向测试面（ABE-ENG-001 §14）由以下诊断码承载：`ABE-CONF-013`（乱序）、
/// `ABE-CONF-014`（缺失）、`ABE-CONF-015`（时钟偏差）、
/// `ABE-CONF-016`（摘要不符）、`ABE-CONF-017`（信任越级）。
#[derive(Clone, Copy, Debug)]
pub struct ConformanceEngine {
    clock_skew_tolerance_seconds: u64,
}

impl Default for ConformanceEngine {
    fn default() -> Self {
        Self {
            clock_skew_tolerance_seconds: DEFAULT_CLOCK_SKEW_TOLERANCE_SECONDS,
        }
    }
}

impl ConformanceEngine {
    /// 构造引擎（使用默认时钟偏差容差）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 设置时钟偏差容差（秒）。
    pub fn with_clock_skew_tolerance_seconds(mut self, seconds: u64) -> Self {
        self.clock_skew_tolerance_seconds = seconds;
        self
    }

    /// 当前时钟偏差容差（秒）。
    pub fn clock_skew_tolerance_seconds(&self) -> u64 {
        self.clock_skew_tolerance_seconds
    }

    /// 执行符合性检查（只检查信封层，不重算 `integrity_digest`）。
    ///
    /// 摘要校验需要载荷字节，见 [`ConformanceEngine::check_with_payloads`]。
    /// 未重算摘要时，`assurance_note` 会明确标注该限制。
    pub fn check(
        &self,
        contract: &RuntimeContract,
        events: &[RuntimeEvent],
        evidence: &[EvidenceEnvelope],
    ) -> ConformanceReport {
        self.evaluate(contract, events, evidence, None)
    }

    /// 执行符合性检查，并用载荷仓库重算 `integrity_digest`。
    ///
    /// 仓库返回 `None`（载荷不可得）时视为「证据不完整」，给出 error 级诊断
    /// —— 缺证据时不得判定完整符合。
    pub fn check_with_payloads(
        &self,
        contract: &RuntimeContract,
        events: &[RuntimeEvent],
        evidence: &[EvidenceEnvelope],
        payloads: &dyn PayloadRepository,
    ) -> ConformanceReport {
        self.evaluate(contract, events, evidence, Some(payloads))
    }

    fn evaluate(
        &self,
        contract: &RuntimeContract,
        events: &[RuntimeEvent],
        evidence: &[EvidenceEnvelope],
        payloads: Option<&dyn PayloadRepository>,
    ) -> ConformanceReport {
        let mut violations = Vec::new();
        let mut diagnostics = Vec::new();

        // 幂等：同一 Evidence ID 只计一次
        let mut seen_evidence: Vec<&str> = Vec::new();
        let mut unique_evidence: Vec<&EvidenceEnvelope> = Vec::new();
        for envelope in evidence {
            let id = envelope.evidence_id.as_str();
            if seen_evidence.contains(&id) {
                diagnostics.push(
                    Diagnostic::warning(
                        DiagnosticCode::new(DiagnosticCategory::Conformance, 12),
                        format!("duplicate evidence id `{id}` ignored (idempotent handling)"),
                    )
                    .element_ref(id.to_string())
                    .build(),
                );
                continue;
            }
            seen_evidence.push(id);
            unique_evidence.push(envelope);
        }

        // 状态转换合法性
        for event in events {
            if event.kind != RuntimeEventKind::StateTransition {
                continue;
            }
            let (source, target) = match (&event.source_state, &event.target_state) {
                (Some(s), Some(t)) => (s.as_str(), t.as_str()),
                _ => {
                    violations.push(Violation {
                        kind: ViolationKind::MalformedTransitionEvent,
                        description: "state transition event is missing source or target state"
                            .to_string(),
                        event_id: Some(event.event_id.as_str().to_string()),
                        element_refs: event.behavior_element_refs.clone(),
                    });
                    continue;
                }
            };
            if !contract.is_transition_allowed(source, target) {
                violations.push(Violation {
                    kind: ViolationKind::UnauthorizedTransition,
                    description: format!(
                        "transition `{source}` -> `{target}` is not allowed by the contract"
                    ),
                    event_id: Some(event.event_id.as_str().to_string()),
                    element_refs: event.behavior_element_refs.clone(),
                });
            }
        }

        // 动作必须在契约允许列表内
        for event in events {
            if !matches!(
                event.kind,
                RuntimeEventKind::ActionDispatched | RuntimeEventKind::ToolCall
            ) {
                continue;
            }
            if let Some(action_id) = &event.action_id {
                let allowed = contract
                    .allowed_actions
                    .iter()
                    .any(|a| a.action_id == *action_id);
                if !allowed {
                    violations.push(Violation {
                        kind: ViolationKind::UnauthorizedAction,
                        description: format!(
                            "action `{}` is not present in the contract's allowed actions",
                            action_id
                        ),
                        event_id: Some(event.event_id.as_str().to_string()),
                        element_refs: event.behavior_element_refs.clone(),
                    });
                }
            }
        }

        // 事件乱序：声明顺序必须与 `observed_at` 的时间序一致。
        // 时间戳不可解析同样意味着无法建立时间序 —— 不得当作「时间一致」。
        let mut previous: Option<(&RuntimeEvent, i64)> = None;
        for event in events {
            match timeline::parse_rfc3339_utc(&event.observed_at) {
                Some(observed_at) => {
                    if let Some((previous_event, previous_observed_at)) = previous {
                        if observed_at < previous_observed_at {
                            diagnostics.push(
                                Diagnostic::error(
                                    DiagnosticCode::new(
                                        DiagnosticCategory::Conformance,
                                        CONF_OUT_OF_ORDER,
                                    ),
                                    format!(
                                        "event `{}` is recorded after `{}` but observed earlier \
                                         ({} < {}) — the trajectory is out of order",
                                        event.event_id,
                                        previous_event.event_id,
                                        event.observed_at,
                                        previous_event.observed_at
                                    ),
                                )
                                .element_ref(format!("event:{}", event.event_id.as_str()))
                                .element_ref(format!("event:{}", previous_event.event_id.as_str()))
                                .remediation(
                                    "order runtime events by observed_at before judging conformance",
                                )
                                .build(),
                            );
                        }
                    }
                    previous = Some((event, observed_at));
                }
                None => {
                    diagnostics.push(
                        Diagnostic::error(
                            DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_OUT_OF_ORDER),
                            format!(
                                "event `{}` has an unparsable RFC 3339 timestamp `{}` — \
                                 the trajectory order cannot be established",
                                event.event_id, event.observed_at
                            ),
                        )
                        .element_ref(format!("event:{}", event.event_id.as_str()))
                        .remediation("emit RFC 3339 UTC timestamps for every runtime event")
                        .build(),
                    );
                }
            }
        }

        // 事件缺失：进入某状态的转换源必须是「已到达的状态」。
        // 若某转换的源状态从未被到达，说明轨迹缺少前序事件（不完整轨迹）。
        let mut reached_states: Vec<String> = contract
            .allowed_states
            .iter()
            .filter(|state| state.initial)
            .map(|state| state.state_id.as_str().to_string())
            .collect();
        for event in events {
            if event.kind != RuntimeEventKind::StateTransition {
                continue;
            }
            let (Some(source), Some(target)) = (&event.source_state, &event.target_state) else {
                continue;
            };
            if !reached_states.iter().any(|state| state == source.as_str()) {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_MISSING_EVENT),
                        format!(
                            "event `{}` starts from state `{}` which is never reached in the \
                             trace — the trajectory is missing the preceding event(s)",
                            event.event_id, source
                        ),
                    )
                    .element_ref(format!("event:{}", event.event_id.as_str()))
                    .element_ref(format!("state:{}", source.as_str()))
                    .remediation(
                        "record the complete event stream, including the transition into the source state",
                    )
                    .build(),
                );
            }
            reached_states.push(target.as_str().to_string());
        }

        // 时钟偏差：证据与其对应工具调用事件的观测时间必须落在容差内。
        for envelope in &unique_evidence {
            let Some(tool_call_id) = &envelope.tool_call_id else {
                continue;
            };
            let Some(event) = events
                .iter()
                .find(|event| event.tool_call_id.as_ref() == Some(tool_call_id))
            else {
                continue;
            };
            let (Some(envelope_observed_at), Some(event_observed_at)) = (
                timeline::parse_rfc3339_utc(&envelope.observed_at),
                timeline::parse_rfc3339_utc(&event.observed_at),
            ) else {
                // 时间戳不可解析 → 无法建立时间基，不得当作「偏差为零」
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_CLOCK_SKEW),
                        format!(
                            "evidence `{}` or its tool-call event `{}` carries an unparsable \
                             RFC 3339 timestamp (`{}` / `{}`) — the clock skew cannot be \
                             established",
                            envelope.evidence_id,
                            event.event_id,
                            envelope.observed_at,
                            event.observed_at
                        ),
                    )
                    .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                    .element_ref(format!("event:{}", event.event_id.as_str()))
                    .remediation("emit RFC 3339 UTC timestamps for evidence and events")
                    .build(),
                );
                continue;
            };
            let skew = (envelope_observed_at - event_observed_at).unsigned_abs();
            if skew > self.clock_skew_tolerance_seconds {
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(DiagnosticCategory::Conformance, CONF_CLOCK_SKEW),
                        format!(
                            "evidence `{}` and tool-call event `{}` differ by {skew}s, exceeding \
                             the clock skew tolerance of {}s — the two timestamps do not share a \
                             trustworthy time base",
                            envelope.evidence_id, event.event_id, self.clock_skew_tolerance_seconds
                        ),
                    )
                    .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                    .element_ref(format!("event:{}", event.event_id.as_str()))
                    .remediation(
                        "synchronise producer clocks or record a single runtime-observed timestamp",
                    )
                    .build(),
                );
            }
        }

        // 证据伪造：信任等级越级（声明的等级不得高于该条证据的策略值）。
        for envelope in &unique_evidence {
            if TrustPolicy::is_trust_escalation(envelope) {
                let ceiling = TrustPolicy::max_assertable(
                    envelope.producer_kind,
                    envelope.evidence_type,
                    envelope.verification_status,
                );
                violations.push(Violation {
                    kind: ViolationKind::TrustEscalation,
                    description: format!(
                        "evidence `{}` declares trust_level `{}` which exceeds the policy value `{}` \
                         for {:?} / {:?} — the trust level is self-asserted",
                        envelope.evidence_id,
                        envelope.trust_level.as_str(),
                        ceiling.as_str(),
                        envelope.producer_kind,
                        envelope.evidence_type
                    ),
                    event_id: None,
                    element_refs: vec![format!("evidence:{}", envelope.evidence_id.as_str())],
                });
                diagnostics.push(
                    Diagnostic::error(
                        DiagnosticCode::new(
                            DiagnosticCategory::Conformance,
                            CONF_TRUST_ESCALATION,
                        ),
                        format!(
                            "evidence `{}` escalates trust_level to `{}` beyond the `{}` policy \
                             value for {:?} / {:?}",
                            envelope.evidence_id,
                            envelope.trust_level.as_str(),
                            ceiling.as_str(),
                            envelope.producer_kind,
                            envelope.evidence_type
                        ),
                    )
                    .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                    .remediation(
                        "derive the trust level from the verification policy instead of declaring it",
                    )
                    .build(),
                );
            }
        }

        // 证据伪造：`integrity_digest` 必须与载荷内容一致（需要载荷仓库）。
        if let Some(payloads) = payloads {
            for envelope in &unique_evidence {
                match payloads.payload(&envelope.payload_ref) {
                    Some(payload) => {
                        if !envelope.verify_integrity(&payload) {
                            violations.push(Violation {
                                kind: ViolationKind::PayloadIntegrity,
                                description: format!(
                                    "evidence `{}` payload does not match its declared \
                                     integrity_digest (payload_ref `{}`)",
                                    envelope.evidence_id, envelope.payload_ref
                                ),
                                event_id: None,
                                element_refs: vec![format!(
                                    "evidence:{}",
                                    envelope.evidence_id.as_str()
                                )],
                            });
                            diagnostics.push(
                                Diagnostic::error(
                                    DiagnosticCode::new(
                                        DiagnosticCategory::Conformance,
                                        CONF_FORGED_DIGEST,
                                    ),
                                    format!(
                                        "evidence `{}` payload digest does not match the declared \
                                         integrity_digest `{}` — the payload was altered after \
                                         the envelope was produced",
                                        envelope.evidence_id, envelope.integrity_digest
                                    ),
                                )
                                .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                                .remediation(
                                    "re-collect the evidence with a digest computed over the exact payload bytes",
                                )
                                .build(),
                            );
                        }
                    }
                    None => {
                        diagnostics.push(
                            Diagnostic::error(
                                DiagnosticCode::new(
                                    DiagnosticCategory::Conformance,
                                    CONF_FORGED_DIGEST,
                                ),
                                format!(
                                    "evidence `{}` payload `{}` is unavailable — integrity cannot \
                                     be verified",
                                    envelope.evidence_id, envelope.payload_ref
                                ),
                            )
                            .element_ref(format!("evidence:{}", envelope.evidence_id.as_str()))
                            .remediation(
                                "ship the evidence payload so integrity can be re-verified",
                            )
                            .build(),
                        );
                    }
                }
            }
        }

        // 强制证据是否齐备
        //
        // 判定必须绑定**生产者**（`producer_kind` + `source`），不能只看
        // `evidence_type` + `trust_level`：只比较后两者时，别的生产者 / 别的来源
        // 产出的单据可以冒名满足本要求 —— 例如 Agent 自述的 `tool_result`
        // （Agent 的策略上界恰好是 `self_reported`）就能填充 `EV-TOOLRESULT`。
        // 绑定规则集中在 `abe_evidence::EvidenceRequirementBinding`，这里只组织诊断。
        let unmet_evidence: Vec<(&str, String)> = contract
            .evidence_requirements
            .iter()
            .filter(|r| r.required_for_completion)
            .filter_map(|requirement| {
                let binding = abe_evidence::EvidenceRequirementBinding {
                    evidence_type: requirement.evidence_type.as_str(),
                    trust_level: requirement.trust_level.as_str(),
                    producer_kind: requirement.producer_kind.as_deref(),
                    source: requirement.source.as_str(),
                };
                unmet_requirement_detail(&binding, evidence)
                    .map(|detail| (requirement.evidence_requirement_id.as_str(), detail))
            })
            .collect();
        for (missing, detail) in &unmet_evidence {
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, 10),
                    format!(
                        "mandatory evidence requirement `{missing}` is not satisfied: {detail}"
                    ),
                )
                .element_ref(format!("evidence:{missing}"))
                .remediation(
                    "collect the mandatory evidence from the producer kind and source the \
                     requirement binds before claiming completion",
                )
                .build(),
            );
        }

        // 事件关联性
        let unlinked_events = events
            .iter()
            .filter(|e| e.behavior_element_refs.is_empty())
            .count();
        if unlinked_events > 0 {
            diagnostics.push(
                Diagnostic::warning(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, 11),
                    format!("{unlinked_events} event(s) cannot be linked to any IR element"),
                )
                .remediation("attach behavior element references to every runtime event")
                .build(),
            );
        }

        let has_error = diagnostics.iter().any(|d| d.is_blocking());
        let status = if !violations.is_empty() {
            ConformanceStatus::NonConforming
        } else if has_error || unlinked_events > 0 {
            // 缺少强制证据、时间序不可信或事件无法关联 IR 元素时，只能给出「部分符合」
            ConformanceStatus::Partial
        } else {
            ConformanceStatus::Conforming
        };

        let base_note = match status {
            ConformanceStatus::Conforming => {
                "all observed events are within the allowed behaviour and mandatory evidence is present"
            }
            ConformanceStatus::Partial => {
                "observed events are within the allowed behaviour but observability or evidence is incomplete"
            }
            ConformanceStatus::NonConforming => "observed events violate the contract",
            ConformanceStatus::Inconclusive => "insufficient information to judge conformance",
        };
        let assurance_note = if payloads.is_none() {
            format!(
                "{base_note}; the integrity_digest of {} evidence item(s) was NOT re-verified \
                 (no payload repository supplied)",
                unique_evidence.len()
            )
        } else {
            base_note.to_string()
        };

        ConformanceReport {
            status,
            violations,
            diagnostics,
            checked_events: events.len(),
            checked_evidence: unique_evidence.len(),
            assurance_note: Some(assurance_note),
        }
    }
}

/// 说明一条强制证据要求为何未被满足 —— 缺的是哪个绑定维度。
///
/// 三种情况分开说：
/// 1. 要求自身未绑定生产者（`producer_kind` / `source` 缺失或不可解析）
///    → 任何信封都无法满足，属于 IR 侧缺陷；
/// 2. 有同类（`evidence_type` 相符）信封，但没有一条通过绑定
///    → 指出最接近的候选缺哪个维度（冒名样本会落在 `producer_kind` / `source`）；
/// 3. 连同类信封都没有 → 直接说缺该类型的证据。
///
/// 返回 `None` 表示要求已被某条信封满足。
fn unmet_requirement_detail(
    binding: &abe_evidence::EvidenceRequirementBinding<'_>,
    evidence: &[abe_evidence::EvidenceEnvelope],
) -> Option<String> {
    if let Some(gap) = binding.requirement_gap() {
        let cause = match gap {
            abe_evidence::BindingGap::UnknownProducerKind => format!(
                "it declares an unknown producer kind `{}`",
                binding.producer_kind.unwrap_or_default().trim()
            ),
            abe_evidence::BindingGap::UnboundProducerKind => {
                "it binds no producer kind".to_string()
            }
            _ => "it binds no source".to_string(),
        };
        return Some(format!(
            "the requirement itself is unsatisfiable ({cause}, dimension `{}`), so no evidence \
             envelope can match it — bind the missing dimension in the IR evidence requirement",
            gap.dimension()
        ));
    }

    if evidence
        .iter()
        .any(|envelope| binding.is_satisfied_by(envelope))
    {
        return None;
    }

    let required = format!(
        "evidence_type `{}`, producer_kind `{}`, source `{}`, trust_level >= `{}`",
        binding.evidence_type,
        binding.producer_kind.unwrap_or_default().trim(),
        binding.source.trim(),
        binding.trust_level
    );

    match evidence
        .iter()
        .find(|envelope| binding.evidence_type_matches(envelope))
    {
        Some(candidate) => {
            let gap = binding
                .gap(candidate)
                .expect("a candidate that is not a match must report a gap");
            Some(format!(
                "no evidence envelope satisfies the binding ({required}); nearest candidate `{}` \
                 (producer `{}`, producer_kind `{}`, source_ref `{}`, trust_level `{}`) misses \
                 `{}`",
                candidate.evidence_id,
                candidate.producer,
                candidate.producer_kind.as_str(),
                candidate.source_ref,
                candidate.trust_level.as_str(),
                gap.dimension()
            ))
        }
        None => Some(format!(
            "no evidence envelope carries `evidence_type` `{}` (the requirement also binds \
             producer_kind `{}` and source `{}`)",
            binding.evidence_type,
            binding.producer_kind.unwrap_or_default().trim(),
            binding.source.trim()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_uses_the_documented_four_state_names() {
        let documented = [
            (ConformanceStatus::Conforming, "\"CONFORMANT\""),
            (ConformanceStatus::NonConforming, "\"NON_CONFORMANT\""),
            (ConformanceStatus::Partial, "\"PARTIAL\""),
            (ConformanceStatus::Inconclusive, "\"INCONCLUSIVE\""),
        ];
        for (status, expected) in documented {
            assert_eq!(
                serde_json::to_string(&status).expect("status serialises"),
                expected
            );
            let parsed: ConformanceStatus =
                serde_json::from_str(expected).expect("status deserialises");
            assert_eq!(parsed, status);
        }
    }

    #[test]
    fn default_clock_skew_tolerance_is_applied() {
        assert_eq!(
            ConformanceEngine::new().clock_skew_tolerance_seconds(),
            DEFAULT_CLOCK_SKEW_TOLERANCE_SECONDS
        );
    }
}

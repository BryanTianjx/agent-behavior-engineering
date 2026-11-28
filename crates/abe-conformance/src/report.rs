//! 符合性报告。

use serde::{Deserialize, Serialize};

use abe_contract::RuntimeContract;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use abe_evidence::EvidenceEnvelope;

use crate::events::{RuntimeEvent, RuntimeEventKind};

/// 符合性结论。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConformanceStatus {
    /// 完全符合。
    Conforming,
    /// 不符合。
    NonConforming,
    /// 部分符合（可观测性不足）。
    Partial,
    /// 无法判定。
    Inconclusive,
}

/// 违规记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Violation {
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
#[derive(Clone, Debug, Default)]
pub struct ConformanceEngine;

impl ConformanceEngine {
    /// 构造引擎。
    pub fn new() -> Self {
        Self
    }

    /// 执行符合性检查。
    ///
    /// 判定规则（ABE-ENG-001 §12.4）：
    /// - 出现禁止行为 / 非法转换 → `NON_CONFORMANT`；
    /// - 缺少强制证据 → 不得判定为完全符合（`PARTIAL`）；
    /// - 事件无法关联 IR 元素 → 至少 `PARTIAL`。
    pub fn check(
        &self,
        contract: &RuntimeContract,
        events: &[RuntimeEvent],
        evidence: &[EvidenceEnvelope],
    ) -> ConformanceReport {
        let mut violations = Vec::new();
        let mut diagnostics = Vec::new();

        // 幂等：同一 Evidence ID 只计一次
        let mut seen_evidence: Vec<&str> = Vec::new();
        let mut unique_evidence = 0usize;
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
            unique_evidence += 1;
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

        // 强制证据是否齐备
        let missing_evidence: Vec<&str> = contract
            .evidence_requirements
            .iter()
            .filter(|r| r.required_for_completion)
            .filter(|r| {
                let required_type = abe_evidence::EvidenceType::parse(&r.evidence_type);
                let required_trust = abe_evidence::TrustLevel::parse(&r.trust_level);
                !evidence.iter().any(|e| {
                    let type_ok = match required_type {
                        Some(t) => e.evidence_type == t,
                        None => e.evidence_type.as_str() == r.evidence_type,
                    };
                    let trust_ok = match required_trust {
                        Some(t) => e.trust_level >= t,
                        None => e.trust_level.as_str() >= r.trust_level.as_str(),
                    };
                    type_ok && trust_ok
                })
            })
            .map(|r| r.evidence_requirement_id.as_str())
            .collect();
        for missing in &missing_evidence {
            diagnostics.push(
                Diagnostic::error(
                    DiagnosticCode::new(DiagnosticCategory::Conformance, 10),
                    format!("mandatory evidence requirement `{missing}` is not satisfied"),
                )
                .element_ref(format!("evidence:{missing}"))
                .remediation("collect the mandatory evidence before claiming completion")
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
            // 缺少强制证据或事件无法关联 IR 元素时，只能给出「部分符合」
            ConformanceStatus::Partial
        } else {
            ConformanceStatus::Conforming
        };

        let assurance_note = match status {
            ConformanceStatus::Conforming => Some(
                "all observed events are within the allowed behaviour and mandatory evidence is present"
                    .to_string(),
            ),
            ConformanceStatus::Partial => Some(
                "observed events are within the allowed behaviour but observability or evidence is incomplete"
                    .to_string(),
            ),
            ConformanceStatus::NonConforming => {
                Some("observed events violate the contract".to_string())
            }
            ConformanceStatus::Inconclusive => {
                Some("insufficient information to judge conformance".to_string())
            }
        };

        ConformanceReport {
            status,
            violations,
            diagnostics,
            checked_events: events.len(),
            checked_evidence: unique_evidence,
            assurance_note,
        }
    }
}

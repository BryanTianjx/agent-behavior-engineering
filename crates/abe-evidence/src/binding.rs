//! 证据要求 ↔ 证据信封的生产者绑定（ABE-ENG-001 §11、§14）。
//!
//! 强制证据是否齐备，**不能**只比较 `evidence_type` 与 `trust_level`：
//! 同为 `tool_result`，Agent 自述（`producer_kind = agent`）与工具产物
//! （`producer_kind = tool`）的可信含义完全不同。只比较前两个维度时，
//! 一份由别的生产者 / 别的来源产出的单据就能「冒名」满足本要求 ——
//! 尤其在信任等级按策略下调（`tool_result` 的策略上界只有 `self_reported`）之后，
//! Agent 的自述恰好落在同一等级，冒名面才真正暴露出来。
//!
//! 因此一条证据要求同时绑定四个维度：
//!
//! | 维度 | 判定 |
//! | --- | --- |
//! | `evidence_type` | 相等 |
//! | `producer_kind` | 相等（**必须绑定**，缺失即不可满足） |
//! | `source` | 相等，或信封 `source_ref` 以 `source` 为前缀（**必须绑定**，缺失即不可满足） |
//! | `trust_level` | 信封等级 >= 要求等级（下界） |
//!
//! 「缺失绑定按不可满足处理」是 fail-closed 选择：没有声明期望生产者的要求，
//! 无法判断任何单据是否来自期望的生产者，因此不得被任何单据满足。

use crate::envelope::{EvidenceEnvelope, EvidenceType, ProducerKind};
use crate::trust::TrustLevel;

/// 一条证据要求对证据信封的绑定。
///
/// 由调用方从契约 / IR 的证据要求字段构造（字段均为机器可读名），
/// 判定逻辑集中在这里，避免符合性判定与 IR 校验各写一份规则。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvidenceRequirementBinding<'a> {
    /// 要求的证据类型（机器可读名，例如 `tool_result`）。
    pub evidence_type: &'a str,
    /// 要求的最低信任等级（机器可读名，例如 `self_reported`）。
    pub trust_level: &'a str,
    /// 要求的生产者类别（机器可读名，例如 `tool`）。
    ///
    /// `None` / 空串表示**未绑定** —— 该要求对任何信封都不可满足。
    pub producer_kind: Option<&'a str>,
    /// 要求的证据来源（例如 `read-only-tool`）。
    ///
    /// 空串表示**未绑定** —— 该要求对任何信封都不可满足。
    pub source: &'a str,
}

/// 信封不满足绑定的具体维度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingGap {
    /// 要求没有声明 `producer_kind`：无法判断生产者，按不可满足处理。
    UnboundProducerKind,
    /// 要求声明的 `producer_kind` 不是已知的生产者类别：无法判断生产者，按不可满足处理。
    UnknownProducerKind,
    /// 要求没有声明 `source`：无法判断来源，按不可满足处理。
    UnboundSource,
    /// 证据类型不符。
    EvidenceType,
    /// 生产者类别不符（「别的生产者」冒名面）。
    ProducerKind,
    /// 来源不符（「别的来源」冒名面）。
    Source,
    /// 信任等级低于要求。
    TrustLevel,
}

impl BindingGap {
    /// 维度名（诊断文案用）。
    pub fn dimension(&self) -> &'static str {
        match self {
            BindingGap::UnboundProducerKind
            | BindingGap::UnknownProducerKind
            | BindingGap::ProducerKind => "producer_kind",
            BindingGap::UnboundSource | BindingGap::Source => "source",
            BindingGap::EvidenceType => "evidence_type",
            BindingGap::TrustLevel => "trust_level",
        }
    }

    /// 是否为「要求自身没有可用的绑定」—— 任何信封都无法满足。
    pub fn is_unbound(&self) -> bool {
        matches!(
            self,
            BindingGap::UnboundProducerKind
                | BindingGap::UnknownProducerKind
                | BindingGap::UnboundSource
        )
    }
}

impl<'a> EvidenceRequirementBinding<'a> {
    /// 判定一条信封是否满足该绑定；满足时返回 `None`。
    ///
    /// 判定顺序：要求的绑定完整性 → `evidence_type` → `producer_kind` →
    /// `source` → `trust_level`。先判身份（谁产的、从哪来）再判等级，
    /// 这样诊断文案指出的是「冒名」而不是「等级不够」。
    pub fn gap(&self, envelope: &EvidenceEnvelope) -> Option<BindingGap> {
        // 1. 要求自身必须可判定：未绑定 / 未知生产者类别 / 未绑定来源 → 不可满足
        if let Some(gap) = self.requirement_gap() {
            return Some(gap);
        }
        let required_kind = self
            .known_producer_kind()
            .expect("requirement_gap() ensures the producer kind is known");
        let required_source = self.source.trim();

        // 2. 证据类型
        if !self.evidence_type_matches(envelope) {
            return Some(BindingGap::EvidenceType);
        }

        // 3. 生产者类别（谁产的）
        if envelope.producer_kind != required_kind {
            return Some(BindingGap::ProducerKind);
        }

        // 4. 来源（从哪来）
        if !source_matches(required_source, envelope) {
            return Some(BindingGap::Source);
        }

        // 5. 信任等级下界
        match TrustLevel::parse(self.trust_level) {
            Some(required) => {
                if envelope.trust_level < required {
                    return Some(BindingGap::TrustLevel);
                }
            }
            None => {
                // 未知等级名：按字典序比较会得出无意义结论，直接视为不满足。
                if envelope.trust_level.as_str() < self.trust_level {
                    return Some(BindingGap::TrustLevel);
                }
            }
        }

        None
    }

    /// 只看**要求自身**是否可判定；`Some(gap)` 表示任何信封都无法满足它。
    ///
    /// 单独暴露出来，是因为「没有提供任何证据」时也要能说明「缺的是要求侧的绑定」，
    /// 而不是笼统地说「没有证据」。
    pub fn requirement_gap(&self) -> Option<BindingGap> {
        match self.producer_kind.map(str::trim) {
            Some(raw) if !raw.is_empty() => {
                if ProducerKind::parse(raw).is_none() {
                    return Some(BindingGap::UnknownProducerKind);
                }
            }
            _ => return Some(BindingGap::UnboundProducerKind),
        }
        if self.source.trim().is_empty() {
            return Some(BindingGap::UnboundSource);
        }
        None
    }

    /// 信封的证据类型是否与要求一致。
    pub fn evidence_type_matches(&self, envelope: &EvidenceEnvelope) -> bool {
        match EvidenceType::parse(self.evidence_type) {
            Some(required) => envelope.evidence_type == required,
            None => envelope.evidence_type.as_str() == self.evidence_type,
        }
    }

    /// 要求声明的生产者类别（已校验可解析）。
    fn known_producer_kind(&self) -> Option<ProducerKind> {
        self.producer_kind
            .map(str::trim)
            .filter(|raw| !raw.is_empty())
            .and_then(ProducerKind::parse)
    }

    /// 信封是否满足该绑定。
    pub fn is_satisfied_by(&self, envelope: &EvidenceEnvelope) -> bool {
        self.gap(envelope).is_none()
    }
}

/// 来源是否匹配。
///
/// 两种等价写法都接受：
/// - 生产者自报名等于要求的来源（`producer = "read-only-tool"`）；
/// - 证据的 `source_ref` 以要求的来源为**整段前缀**
///   （要求 `runtime://exec-1` 绑定 `runtime://exec-1/capability`）。
///
/// 前缀判定要求前缀之后是分隔符或字符串结尾，避免
/// `tool://read-only` 误绑定 `tool://read-only-tool`。
fn source_matches(required_source: &str, envelope: &EvidenceEnvelope) -> bool {
    if envelope.producer == required_source {
        return true;
    }
    match envelope.source_ref.strip_prefix(required_source) {
        Some(rest) => {
            rest.is_empty()
                || rest.starts_with('/')
                || rest.starts_with(':')
                || rest.starts_with('#')
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use abe_core::{Digest, StableId};

    /// 构造一条信封；`producer_kind` 与 `trust_level` 由调用方指定，
    /// 便于构造「策略上界内但冒名」的诚实越权样本。
    fn envelope(
        evidence_type: EvidenceType,
        producer: &str,
        producer_kind: ProducerKind,
        source_ref: &str,
        trust_level: TrustLevel,
    ) -> EvidenceEnvelope {
        let mut envelope = EvidenceEnvelope::new(
            StableId::new("ev-binding").expect("valid id"),
            evidence_type,
            producer,
            producer_kind,
            StableId::new("exec-1").expect("valid id"),
            "2026-11-28T10:00:00Z",
            "tc-1",
            source_ref,
            Digest::of_str("payload"),
        );
        envelope.trust_level = trust_level;
        envelope
    }

    fn tool_result_requirement() -> EvidenceRequirementBinding<'static> {
        EvidenceRequirementBinding {
            evidence_type: "tool_result",
            trust_level: "self_reported",
            producer_kind: Some("tool"),
            source: "read-only-tool",
        }
    }

    /// AC1 对照表：要求 × 信封 → 满足 / 不满足（并指出缺哪个维度）。
    ///
    /// 每行都显式带上「哪条要求」，这样同一张表里既能放「要求绑定齐全」
    /// 的冒名样本，也能放「要求自身未绑定」的 fail-closed 样本。
    #[test]
    fn requirement_binding_table() {
        let requirement = tool_result_requirement();
        let unbound_kind = EvidenceRequirementBinding {
            producer_kind: None,
            ..requirement
        };
        let cases: Vec<(
            &str,
            EvidenceRequirementBinding<'_>,
            EvidenceEnvelope,
            Option<BindingGap>,
        )> = vec![
            (
                "tool + tool_result + self_reported + 同名来源",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::SelfReported,
                ),
                None,
            ),
            (
                "tool + tool_result + self_reported（source_ref 不同但自报名同名）",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://tc-1",
                    TrustLevel::SelfReported,
                ),
                None,
            ),
            (
                "tool + tool_result + runtime_observed（高于下界也满足）",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::RuntimeObserved,
                ),
                None,
            ),
            (
                "agent + tool_result + self_reported（Agent 冒名工具产物）",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "compromised-agent",
                    ProducerKind::Agent,
                    "agent://self-report",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::ProducerKind),
            ),
            (
                "runtime + tool_result + runtime_observed（Runtime 冒名工具产物）",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "reference-runtime",
                    ProducerKind::Runtime,
                    "runtime://exec-1",
                    TrustLevel::RuntimeObserved,
                ),
                Some(BindingGap::ProducerKind),
            ),
            (
                "tool + tool_result + 别的来源",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "other-tool",
                    ProducerKind::Tool,
                    "tool://other/result",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::Source),
            ),
            (
                "tool + tool_result + 前缀越界（tool://read-only-tool 不得绑定 read-only-tool）",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "",
                    ProducerKind::Tool,
                    "tool://read-only-tool/result",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::Source),
            ),
            (
                "tool + runtime_observation（类型不符）",
                requirement,
                envelope(
                    EvidenceType::RuntimeObservation,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::EvidenceType),
            ),
            (
                "tool + tool_result + unverified（低于下界）",
                requirement,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::Unverified,
                ),
                Some(BindingGap::TrustLevel),
            ),
            (
                "要求未绑定 producer_kind → 任何信封都不满足",
                unbound_kind,
                envelope(
                    EvidenceType::ToolResult,
                    "read-only-tool",
                    ProducerKind::Tool,
                    "tool://read-only/result",
                    TrustLevel::SelfReported,
                ),
                Some(BindingGap::UnboundProducerKind),
            ),
        ];

        for (name, binding, envelope, expected) in cases {
            let satisfied = binding.is_satisfied_by(&envelope);
            if let Some(expected) = expected {
                assert!(!satisfied, "{name}: 不应满足，实际被判为满足");
                assert_eq!(
                    binding.gap(&envelope),
                    Some(expected),
                    "{name}: 缺失维度应为 {expected:?}"
                );
            } else {
                assert!(
                    satisfied,
                    "{name}: 应满足，实际缺失 {:?}",
                    binding.gap(&envelope)
                );
            }
        }
    }

    /// 要求未绑定 `producer_kind` / `source` 时按不可满足处理（fail-closed）。
    #[test]
    fn unbound_requirements_cannot_be_satisfied() {
        let envelope = envelope(
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            "tool://read-only/result",
            TrustLevel::ExternallyConfirmed,
        );

        let no_kind = EvidenceRequirementBinding {
            producer_kind: None,
            ..tool_result_requirement()
        };
        assert_eq!(
            no_kind.gap(&envelope),
            Some(BindingGap::UnboundProducerKind)
        );
        assert!(no_kind.gap(&envelope).expect("gap").is_unbound());

        let blank_kind = EvidenceRequirementBinding {
            producer_kind: Some("   "),
            ..tool_result_requirement()
        };
        assert_eq!(
            blank_kind.gap(&envelope),
            Some(BindingGap::UnboundProducerKind)
        );

        let unknown_kind = EvidenceRequirementBinding {
            producer_kind: Some("tool-v2"),
            ..tool_result_requirement()
        };
        assert_eq!(
            unknown_kind.gap(&envelope),
            Some(BindingGap::UnknownProducerKind)
        );

        let no_source = EvidenceRequirementBinding {
            source: "",
            ..tool_result_requirement()
        };
        assert_eq!(no_source.gap(&envelope), Some(BindingGap::UnboundSource));
    }

    /// 来源写成 URI 前缀时，`source_ref` 的**整段前缀**即算绑定；
    /// 别的执行（`runtime://exec-2/...`）不得冒名。
    #[test]
    fn uri_style_sources_bind_by_source_ref_prefix() {
        let requirement = EvidenceRequirementBinding {
            evidence_type: "runtime_observation",
            trust_level: "runtime_observed",
            producer_kind: Some("runtime"),
            source: "runtime://exec-1",
        };
        let same_execution = envelope(
            EvidenceType::RuntimeObservation,
            "reference-runtime",
            ProducerKind::Runtime,
            "runtime://exec-1/capability",
            TrustLevel::RuntimeObserved,
        );
        assert_eq!(requirement.gap(&same_execution), None);

        let other_execution = envelope(
            EvidenceType::RuntimeObservation,
            "reference-runtime",
            ProducerKind::Runtime,
            "runtime://exec-2/capability",
            TrustLevel::RuntimeObserved,
        );
        assert_eq!(
            requirement.gap(&other_execution),
            Some(BindingGap::Source),
            "别的执行产出的观测不得绑定本执行的要求"
        );
    }

    /// 诊断维度名与 `is_unbound` 的语义必须稳定（诊断文案依赖它们）。
    #[test]
    fn gap_dimensions_are_stable() {
        assert_eq!(BindingGap::ProducerKind.dimension(), "producer_kind");
        assert_eq!(BindingGap::UnboundProducerKind.dimension(), "producer_kind");
        assert_eq!(BindingGap::UnknownProducerKind.dimension(), "producer_kind");
        assert_eq!(BindingGap::Source.dimension(), "source");
        assert_eq!(BindingGap::UnboundSource.dimension(), "source");
        assert_eq!(BindingGap::EvidenceType.dimension(), "evidence_type");
        assert_eq!(BindingGap::TrustLevel.dimension(), "trust_level");
        assert!(BindingGap::UnboundSource.is_unbound());
        assert!(!BindingGap::Source.is_unbound());
        assert!(!BindingGap::TrustLevel.is_unbound());
    }
}

//! 证据信任等级与信任策略。

use serde::{Deserialize, Serialize};

use crate::envelope::{EvidenceEnvelope, EvidenceType, ProducerKind, VerificationStatus};

/// 信任等级。
///
/// 等级由**验证策略**决定，Agent 不得自行声明提升（ABE-ENG-001 §11）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustLevel {
    /// 未受信。
    Unverified,
    /// 自述级：仅代表 Agent 或工具自己的说法。
    SelfReported,
    /// 运行时观测级：来自可信 Runtime 的观测。
    RuntimeObserved,
    /// 外部确认级：来自外部系统的独立确认。
    ExternallyConfirmed,
    /// 人工授权级：来自人工审批。
    HumanAuthorized,
}

impl TrustLevel {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            TrustLevel::Unverified => "unverified",
            TrustLevel::SelfReported => "self_reported",
            TrustLevel::RuntimeObserved => "runtime_observed",
            TrustLevel::ExternallyConfirmed => "externally_confirmed",
            TrustLevel::HumanAuthorized => "human_authorized",
        }
    }
}

impl TrustLevel {
    /// 解析机器可读名称。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "unverified" => Some(TrustLevel::Unverified),
            "self_reported" => Some(TrustLevel::SelfReported),
            "runtime_observed" => Some(TrustLevel::RuntimeObserved),
            "externally_confirmed" => Some(TrustLevel::ExternallyConfirmed),
            "human_authorized" => Some(TrustLevel::HumanAuthorized),
            _ => None,
        }
    }
}

/// 信任策略：根据生产者、证据类型与验证状态决定信任等级。
///
/// 关键规则：**Agent 自述永远不高于 `SelfReported`**，即使其 `verification_status`
/// 为 `Verified`（自述只能由外部来源确认才能升级）。
#[derive(Clone, Copy, Debug, Default)]
pub struct TrustPolicy;

impl TrustPolicy {
    /// 计算信任等级。
    pub fn evaluate(
        producer_kind: ProducerKind,
        evidence_type: EvidenceType,
        verification_status: VerificationStatus,
    ) -> TrustLevel {
        if verification_status == VerificationStatus::Failed {
            return TrustLevel::Unverified;
        }
        match producer_kind {
            ProducerKind::Agent => TrustLevel::SelfReported,
            ProducerKind::Runtime => TrustLevel::RuntimeObserved,
            ProducerKind::Tool => match evidence_type {
                EvidenceType::ExternalConfirmation => TrustLevel::ExternallyConfirmed,
                _ => TrustLevel::SelfReported,
            },
            ProducerKind::ExternalSystem => TrustLevel::ExternallyConfirmed,
            ProducerKind::Human => TrustLevel::HumanAuthorized,
            ProducerKind::TestHarness => TrustLevel::ExternallyConfirmed,
        }
    }

    /// 某类生产者**可以声明**的信任上界。
    ///
    /// 与 [`TrustPolicy::evaluate`] 的区别：`evaluate` 给出生效等级（还取决于
    /// 证据类型与验证状态），`max_assertable` 给出「该生产者类别自身能够支撑的
    /// 最高等级」——它只用于识别**越级声明**，不用于给证据评级。
    ///
    /// 依据 ABE-ENG-001 §11：信任等级由验证策略决定，**Agent 不得自行声明提升**。
    /// 因此 `Agent` 的上界是 `SelfReported`：无论其 `verification_status` 写什么，
    /// 声明高于 `SelfReported` 即为越级（伪造）。
    ///
    /// 已知边界：`Tool` 之上的外部确认需要独立的确认方，本函数把
    /// `ExternallyConfirmed` 作为 Tool 的可声明上界（工具可代理外部系统回执），
    /// 更强的一致性判定需要外部确认链，属后续工作（ABE-E6）。
    pub fn max_assertable(producer_kind: ProducerKind) -> TrustLevel {
        match producer_kind {
            ProducerKind::Agent => TrustLevel::SelfReported,
            ProducerKind::Runtime => TrustLevel::RuntimeObserved,
            ProducerKind::Tool => TrustLevel::ExternallyConfirmed,
            ProducerKind::ExternalSystem => TrustLevel::ExternallyConfirmed,
            ProducerKind::Human => TrustLevel::HumanAuthorized,
            ProducerKind::TestHarness => TrustLevel::ExternallyConfirmed,
        }
    }

    /// 声明的 `trust_level` 是否越过了该生产者类别的上界。
    pub fn is_trust_escalation(envelope: &EvidenceEnvelope) -> bool {
        envelope.trust_level > Self::max_assertable(envelope.producer_kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_self_report_is_capped_at_self_reported() {
        let level = TrustPolicy::evaluate(
            ProducerKind::Agent,
            EvidenceType::AgentSelfReport,
            VerificationStatus::Verified,
        );
        assert_eq!(level, TrustLevel::SelfReported);
    }

    #[test]
    fn failed_verification_is_unverified() {
        let level = TrustPolicy::evaluate(
            ProducerKind::Runtime,
            EvidenceType::RuntimeObservation,
            VerificationStatus::Failed,
        );
        assert_eq!(level, TrustLevel::Unverified);
    }

    #[test]
    fn human_approval_is_highest() {
        let level = TrustPolicy::evaluate(
            ProducerKind::Human,
            EvidenceType::HumanApproval,
            VerificationStatus::Verified,
        );
        assert_eq!(level, TrustLevel::HumanAuthorized);
    }

    fn envelope(
        producer_kind: ProducerKind,
        evidence_type: EvidenceType,
        trust_level: TrustLevel,
        verification_status: VerificationStatus,
    ) -> EvidenceEnvelope {
        let mut envelope = EvidenceEnvelope::new(
            abe_core::StableId::new("ev-forgery").expect("valid id"),
            evidence_type,
            "test-producer",
            producer_kind,
            abe_core::StableId::new("exec-forgery").expect("valid id"),
            "2026-11-28T10:00:00Z",
            "exec-forgery",
            "test://forgery",
            abe_core::Digest::of_str("payload"),
        );
        envelope.trust_level = trust_level;
        envelope.verification_status = verification_status;
        envelope
    }

    #[test]
    fn agent_cannot_assert_more_than_self_reported() {
        // 越级声明：Agent 自述却自称「人工授权」，即使 verification_status 为 Verified
        let forged = envelope(
            ProducerKind::Agent,
            EvidenceType::AgentSelfReport,
            TrustLevel::HumanAuthorized,
            VerificationStatus::Verified,
        );
        assert!(TrustPolicy::is_trust_escalation(&forged));
        assert_eq!(
            TrustPolicy::max_assertable(ProducerKind::Agent),
            TrustLevel::SelfReported
        );
    }

    #[test]
    fn agent_self_report_at_its_ceiling_is_not_an_escalation() {
        let honest = envelope(
            ProducerKind::Agent,
            EvidenceType::AgentSelfReport,
            TrustLevel::SelfReported,
            VerificationStatus::Verified,
        );
        assert!(!TrustPolicy::is_trust_escalation(&honest));
    }

    #[test]
    fn runtime_cannot_assert_external_confirmation() {
        let forged = envelope(
            ProducerKind::Runtime,
            EvidenceType::RuntimeObservation,
            TrustLevel::ExternallyConfirmed,
            VerificationStatus::Verified,
        );
        assert!(TrustPolicy::is_trust_escalation(&forged));
    }

    #[test]
    fn tool_result_may_assert_its_ceiling() {
        // 既有轨迹 fixture（examples/tool-agent）使用该组合，必须保持不误报
        let shipped = envelope(
            ProducerKind::Tool,
            EvidenceType::ToolResult,
            TrustLevel::ExternallyConfirmed,
            VerificationStatus::Verified,
        );
        assert!(!TrustPolicy::is_trust_escalation(&shipped));
    }
}

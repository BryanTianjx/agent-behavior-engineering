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

    /// 一条证据**最多可以声明**的信任等级。
    ///
    /// 可声明上界**就是**策略值 [`TrustPolicy::evaluate`]：信任等级只由验证策略
    /// 决定（ABE-ENG-001 §11「证据可信度不得由 Agent 自己声明提升；信任等级由
    /// 验证策略决定」）。因此不存在「生产者类别自带的额外额度」——`evaluate`
    /// 既是生效等级，也是可声明上界，声明更高即为越级（伪造）。
    ///
    /// 条件放宽只有一处，且由**证据类型**承载，不由生产者类别承载：
    /// `Tool` 只有在证据类型为 [`EvidenceType::ExternalConfirmation`]（工具只是
    /// **代理**外部系统的确认回执）时才可声明 `ExternallyConfirmed`；同为 `Tool`
    /// 的 `tool_result` 只是工具自己的说法，上界是 `SelfReported`。这样既不误报
    /// 合法的「工具转呈外部确认」，也不会让工具用自己的产物给自己升两级。
    pub fn max_assertable(
        producer_kind: ProducerKind,
        evidence_type: EvidenceType,
        verification_status: VerificationStatus,
    ) -> TrustLevel {
        Self::evaluate(producer_kind, evidence_type, verification_status)
    }

    /// 声明的 `trust_level` 是否越过了该条证据的策略上界。
    pub fn is_trust_escalation(envelope: &EvidenceEnvelope) -> bool {
        envelope.trust_level
            > Self::max_assertable(
                envelope.producer_kind,
                envelope.evidence_type,
                envelope.verification_status,
            )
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
            TrustPolicy::max_assertable(
                ProducerKind::Agent,
                EvidenceType::AgentSelfReport,
                VerificationStatus::Verified
            ),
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

    /// AC1 对照表：策略值即参考实现应产出的值（`evaluate` == `max_assertable`）。
    #[test]
    fn policy_value_is_the_assertable_ceiling_for_every_producer_and_type() {
        let table = [
            (
                ProducerKind::Agent,
                EvidenceType::AgentSelfReport,
                TrustLevel::SelfReported,
            ),
            (
                ProducerKind::Runtime,
                EvidenceType::RuntimeObservation,
                TrustLevel::RuntimeObserved,
            ),
            (
                ProducerKind::Runtime,
                EvidenceType::ToolResult,
                TrustLevel::RuntimeObserved,
            ),
            (
                ProducerKind::Tool,
                EvidenceType::ToolResult,
                TrustLevel::SelfReported,
            ),
            (
                ProducerKind::Tool,
                EvidenceType::ExternalConfirmation,
                TrustLevel::ExternallyConfirmed,
            ),
            (
                ProducerKind::ExternalSystem,
                EvidenceType::ToolResult,
                TrustLevel::ExternallyConfirmed,
            ),
            (
                ProducerKind::Human,
                EvidenceType::HumanApproval,
                TrustLevel::HumanAuthorized,
            ),
            (
                ProducerKind::TestHarness,
                EvidenceType::TestResult,
                TrustLevel::ExternallyConfirmed,
            ),
        ];
        for (producer_kind, evidence_type, expected) in table {
            assert_eq!(
                TrustPolicy::evaluate(producer_kind, evidence_type, VerificationStatus::Verified),
                expected,
                "evaluate({producer_kind:?}, {evidence_type:?}) 与策略表不一致"
            );
            assert_eq!(
                TrustPolicy::max_assertable(
                    producer_kind,
                    evidence_type,
                    VerificationStatus::Verified
                ),
                expected,
                "可声明上界必须等于策略值（{producer_kind:?}, {evidence_type:?}）"
            );
        }
    }

    #[test]
    fn tool_result_at_its_ceiling_is_not_an_escalation() {
        // 诚实产出：工具结果按策略只能自述（SelfReported），恰好在上界上
        let honest = envelope(
            ProducerKind::Tool,
            EvidenceType::ToolResult,
            TrustLevel::SelfReported,
            VerificationStatus::Verified,
        );
        assert!(!TrustPolicy::is_trust_escalation(&honest));
    }

    #[test]
    fn tool_result_cannot_claim_external_confirmation() {
        // 回归：参考 Runtime 曾经把 tool_result 直接写成 externally_confirmed，
        // 比策略值高两级 —— 该声明现在必须被识别为越级（ABE-CONF-017）。
        let forged = envelope(
            ProducerKind::Tool,
            EvidenceType::ToolResult,
            TrustLevel::ExternallyConfirmed,
            VerificationStatus::Verified,
        );
        assert!(TrustPolicy::is_trust_escalation(&forged));
        assert_eq!(
            TrustPolicy::max_assertable(
                ProducerKind::Tool,
                EvidenceType::ToolResult,
                VerificationStatus::Verified
            ),
            TrustLevel::SelfReported
        );
    }

    #[test]
    fn tool_relayed_external_confirmation_is_not_an_escalation() {
        // 有条件放宽：工具**代理**外部确认（证据类型本身是 external_confirmation）
        // 时才能声明 externally_confirmed，这种情况不得误报。
        let relayed = envelope(
            ProducerKind::Tool,
            EvidenceType::ExternalConfirmation,
            TrustLevel::ExternallyConfirmed,
            VerificationStatus::Verified,
        );
        assert!(!TrustPolicy::is_trust_escalation(&relayed));
    }

    #[test]
    fn failed_verification_cannot_assert_a_trust_level() {
        // 验证失败时策略值为 unverified，任何更高的声明都是自证
        let forged = envelope(
            ProducerKind::Tool,
            EvidenceType::ToolResult,
            TrustLevel::SelfReported,
            VerificationStatus::Failed,
        );
        assert!(TrustPolicy::is_trust_escalation(&forged));
    }
}

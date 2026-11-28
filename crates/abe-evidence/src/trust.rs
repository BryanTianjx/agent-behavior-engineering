//! 证据信任等级与信任策略。

use serde::{Deserialize, Serialize};

use crate::envelope::{EvidenceType, ProducerKind, VerificationStatus};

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
}

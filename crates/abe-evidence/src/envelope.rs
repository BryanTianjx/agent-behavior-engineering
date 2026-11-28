//! Evidence Envelope。

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId};

use crate::trust::TrustLevel;

/// 证据类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceType {
    /// Agent 自述（可信度最低）。
    AgentSelfReport,
    /// Runtime 观测。
    RuntimeObservation,
    /// 工具返回。
    ToolResult,
    /// 外部系统确认。
    ExternalConfirmation,
    /// 人工审批。
    HumanApproval,
    /// 测试结果。
    TestResult,
}

impl EvidenceType {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            EvidenceType::AgentSelfReport => "agent_self_report",
            EvidenceType::RuntimeObservation => "runtime_observation",
            EvidenceType::ToolResult => "tool_result",
            EvidenceType::ExternalConfirmation => "external_confirmation",
            EvidenceType::HumanApproval => "human_approval",
            EvidenceType::TestResult => "test_result",
        }
    }

    /// 解析机器可读名称。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "agent_self_report" => Some(EvidenceType::AgentSelfReport),
            "runtime_observation" => Some(EvidenceType::RuntimeObservation),
            "tool_result" => Some(EvidenceType::ToolResult),
            "external_confirmation" => Some(EvidenceType::ExternalConfirmation),
            "human_approval" => Some(EvidenceType::HumanApproval),
            "test_result" => Some(EvidenceType::TestResult),
            _ => None,
        }
    }
}

/// 生产者类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProducerKind {
    /// Agent 自述。
    Agent,
    /// Runtime。
    Runtime,
    /// 工具。
    Tool,
    /// 外部系统。
    ExternalSystem,
    /// 人工。
    Human,
    /// 测试框架。
    TestHarness,
}

impl ProducerKind {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            ProducerKind::Agent => "agent",
            ProducerKind::Runtime => "runtime",
            ProducerKind::Tool => "tool",
            ProducerKind::ExternalSystem => "external_system",
            ProducerKind::Human => "human",
            ProducerKind::TestHarness => "test_harness",
        }
    }

    /// 解析机器可读名称。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "agent" => Some(ProducerKind::Agent),
            "runtime" => Some(ProducerKind::Runtime),
            "tool" => Some(ProducerKind::Tool),
            "external_system" => Some(ProducerKind::ExternalSystem),
            "human" => Some(ProducerKind::Human),
            "test_harness" => Some(ProducerKind::TestHarness),
            _ => None,
        }
    }
}

/// 验证状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStatus {
    /// 未验证。
    Unverified,
    /// 已验证。
    Verified,
    /// 验证失败。
    Failed,
    /// 无法验证。
    Inconclusive,
}

/// Evidence Envelope。
///
/// 结构对应 ABE-ENG-001 §7.3。Envelope 本身**不**意味着 ABE 已验证 payload 的真实性。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceEnvelope {
    /// 证据标识（幂等去重键）。
    pub evidence_id: StableId,
    /// 证据类型。
    pub evidence_type: EvidenceType,
    /// 生产者。
    pub producer: String,
    /// 生产者类别。
    pub producer_kind: ProducerKind,
    /// 所属执行。
    pub execution_id: StableId,
    /// 所属尝试（可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_id: Option<StableId>,
    /// 所属工具调用（可选）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<StableId>,
    /// 关联的行为元素引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub behavior_element_refs: Vec<String>,
    /// 观测时间戳（RFC 3339）。
    pub observed_at: String,
    /// 关联键。
    pub correlation_id: String,
    /// 证据来源引用。
    pub source_ref: String,
    /// 完整性摘要。
    pub integrity_digest: Digest,
    /// 信任等级。
    pub trust_level: TrustLevel,
    /// 验证状态。
    pub verification_status: VerificationStatus,
    /// 载荷媒体类型。
    pub payload_media_type: String,
    /// 载荷引用。
    pub payload_ref: String,
}

impl EvidenceEnvelope {
    /// 构造证据封装。
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        evidence_id: StableId,
        evidence_type: EvidenceType,
        producer: impl Into<String>,
        producer_kind: ProducerKind,
        execution_id: StableId,
        observed_at: impl Into<String>,
        correlation_id: impl Into<String>,
        source_ref: impl Into<String>,
        integrity_digest: Digest,
    ) -> Self {
        Self {
            evidence_id,
            evidence_type,
            producer: producer.into(),
            producer_kind,
            execution_id,
            attempt_id: None,
            tool_call_id: None,
            behavior_element_refs: Vec::new(),
            observed_at: observed_at.into(),
            correlation_id: correlation_id.into(),
            source_ref: source_ref.into(),
            integrity_digest,
            trust_level: TrustLevel::Unverified,
            verification_status: VerificationStatus::Unverified,
            payload_media_type: "application/json".to_string(),
            payload_ref: String::new(),
        }
    }

    /// 校验给定载荷是否与声明的 `integrity_digest` 一致。
    ///
    /// Envelope 本身不证明 payload 真实 —— 只有拿到载荷字节并重算摘要，
    /// 才能判断声明与内容是否一致（ABE-ENG-001 §7.3、§11）。
    pub fn verify_integrity(&self, payload: &[u8]) -> bool {
        Digest::of_bytes(payload) == self.integrity_digest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(integrity_digest: Digest) -> EvidenceEnvelope {
        EvidenceEnvelope::new(
            StableId::new("ev-1").expect("valid id"),
            EvidenceType::ToolResult,
            "read-only-tool",
            ProducerKind::Tool,
            StableId::new("exec-1").expect("valid id"),
            "2026-11-28T10:00:00Z",
            "tc-1",
            "tool://tc-1",
            integrity_digest,
        )
    }

    #[test]
    fn matching_payload_passes_integrity_check() {
        let payload = br#"{"result":"ok"}"#;
        let envelope = envelope(Digest::of_bytes(payload));
        assert!(envelope.verify_integrity(payload));
    }

    #[test]
    fn tampered_payload_fails_integrity_check() {
        let envelope = envelope(Digest::of_str(r#"{"result":"ok"}"#));
        assert!(!envelope.verify_integrity(br#"{"result":"tampered"}"#));
    }
}

//! `abe-evidence` — Evidence Envelope 与信任 / 完整性 / 关联校验。
//!
//! 约束（ABE-ENG-001 §5、§11）：
//! - 本 crate **不**伪造或提升证据可信级别；
//! - 信任等级必须由受信来源策略、签名 / 校验机制和验证结果共同决定；
//! - Agent 自述必须与 Runtime 观测、外部系统确认、人工审批明确区分。

#![forbid(unsafe_code)]

pub mod binding;
pub mod envelope;
pub mod trust;

pub use binding::{BindingGap, EvidenceRequirementBinding};
pub use envelope::{EvidenceEnvelope, EvidenceType, ProducerKind, VerificationStatus};
pub use trust::{TrustLevel, TrustPolicy};

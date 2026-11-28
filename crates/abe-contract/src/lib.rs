//! `abe-contract` — Runtime Contract 类型、Schema 与兼容性检查。
//!
//! Runtime Contract 是 ABE 交给接入方 Runtime 的**不可变发布物**：
//! 只描述允许行为与约束，**不**携带可直接使用的密钥或 Capability Token
//! （ABE-ENG-001 §7.2、§11）。
//!
//! 约束（ABE-ENG-001 §5）：本 crate **不**负责 Runtime 实际执行。

#![forbid(unsafe_code)]

pub mod compatibility;
pub mod contract;

pub use compatibility::{CompatibilityReport, RuntimeCompatibility};
pub use contract::{
    ActionConstraint, CapabilityRequirement, ContractAction, ContractState, ContractTransition,
    EvidenceBinding, ProhibitedBehavior, RetryTimeoutPolicy, RuntimeContract,
};

//! `abe-domain` — ABE 领域模型层。
//!
//! 承载 Agent / Actor / Goal / Task / Action / State / Message / Resource 等领域实体
//! 以及它们之间的引用关系（ABE-ARCH-001 §5）。
//!
//! 约束（ABE-ENG-001 §5）：本 crate **不**依赖 API、数据库和外部 Parser，
//! 也**不**依赖任何具体 Backend 或第三方 CLI。

#![forbid(unsafe_code)]

pub mod actor;
pub mod agent;
pub mod goal;
pub mod message;
pub mod resource;
pub mod state;
pub mod task;

pub use actor::{Actor, ActorKind};
pub use agent::{AgentDefinition, AgentKind};
pub use goal::{AcceptanceCriterion, Goal};
pub use message::{Message, MessageDirection};
pub use resource::{Resource, ResourceKind};
pub use state::{BehaviorState, StateKind, TransitionGuard};
pub use task::{BehaviorAction, RetryClass, RiskClass, TimeoutPolicy};

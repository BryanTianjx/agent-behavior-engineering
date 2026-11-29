//! `abe-domain` — the ABE domain model layer.
//!
//! It carries domain entities such as Agent / Actor / Goal / Task / Action / State / Message / Resource
//! and the reference relationships between them (ABE-ARCH-001 §5).
//!
//! Constraint (ABE-ENG-001 §5): this crate does **not** depend on the API, databases, or external parsers,
//! nor on any concrete Backend or third-party CLI.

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

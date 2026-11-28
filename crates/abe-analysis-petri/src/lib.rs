//! `abe-analysis-petri` — Petri 网投影与可达性 / 死锁分析 Adapter。
//!
//! 首期支持普通 P/T 网；彩色网与时间 Petri 网延后（ABE-ENG-001 §4）。
//! 约束（ABE-ENG-001 §5）：**不**作为通用 Runtime Scheduler。
//!
//! 模块划分：
//! - [`net`]：网结构、标记与点火语义；
//! - [`projection`]：Canonical IR → P/T 网投影（含显式省略的语义维度）；
//! - [`analysis`]：标记图可达性与死锁分析（有界探索，截断即结论不完整）；
//! - [`verifier`]：`FormalVerifier` 适配，供 `abe verify --verifier petri` 使用。
//!
//! 结论语义（ABE-ENG-001 §8.3）：探索被截断时结论是 `UNKNOWN`，
//! **不得**把「没找到反例」当成「已证明」。

#![forbid(unsafe_code)]

pub mod analysis;
pub mod net;
pub mod projection;
pub mod verifier;

pub use analysis::{DeadlockReport, PetriAnalyzer, ReachabilityReport, DEFAULT_MAX_MARKINGS};
pub use net::{Marking, PetriNet, PetriPlace, PetriTransition};
pub use projection::{project_to_petri_net, OMITTED_SEMANTICS};
pub use verifier::{PetriVerifier, PETRI_SUPPORTED_PROPERTY_TYPES};

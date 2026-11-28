//! `abe-analysis-petri` — Petri 网投影与可达性 / 死锁分析 Adapter。
//!
//! 首期支持 P/T Net；彩色网与时间 Petri 网延后（ABE-ENG-001 §4）。
//! 约束（ABE-ENG-001 §5）：**不**作为通用 Runtime Scheduler。

#![forbid(unsafe_code)]

pub mod analysis;
pub mod projection;

pub use analysis::{DeadlockReport, PetriAnalyzer, ReachabilityReport};
pub use projection::{project_to_petri_net, PetriNet};

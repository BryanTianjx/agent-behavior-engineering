//! `abe-backend-msc` — IR ↔ MSC 子集生成 / 解析 Adapter。
//!
//! MSC（Message Sequence Chart）是**交互行为**的主要 Backend。
//! 约束（ABE-ENG-001 §5）：本 crate **不**定义 Canonical IR 语义。

#![forbid(unsafe_code)]

pub mod generator;
pub mod parser;

pub use generator::{MscBackend, MSC_SUBSET_VERSION};
pub use parser::parse_msc;

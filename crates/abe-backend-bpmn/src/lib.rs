//! `abe-backend-bpmn` — IR ↔ BPMN 2.0 XML 子集转换。
//!
//! 约束（ABE-ENG-001 §5）：
//! - **不**把 BPMN 作为全平台唯一流程事实源；
//! - 声明支持的元素子集与扩展字段。

#![forbid(unsafe_code)]

pub mod generator;
pub mod parser;

pub use generator::{BpmnBackend, BPMN_SUBSET_VERSION};
pub use parser::parse_bpmn;

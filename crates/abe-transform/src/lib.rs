//! `abe-transform` — 转换规则、映射清单与损失 / 假设记录。
//!
//! 所有转换必须声明映射类型（Lossless Mapping / Refinement / Projection /
//! Approximation）、假设与语义损失（ABE-ARCH-001 §8）。
//! 约束（ABE-ENG-001 §5）：**不**隐式丢弃语义。

#![forbid(unsafe_code)]

pub mod manifest;
pub mod rules;

pub use manifest::{MappingManifest, MappingRecord, MappingType, SemanticLoss};
pub use rules::{TransformationRule, TransformationRuleSet};

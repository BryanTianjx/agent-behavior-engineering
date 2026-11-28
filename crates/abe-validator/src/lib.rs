//! `abe-validator` — Schema 之后的语义规则、引用完整性与 Profile 规则。
//!
//! 约束（ABE-ENG-001 §5）：本 crate **不**直接调用外部形式化工具；
//! 它只做静态语义判定并产出可定位诊断。

#![forbid(unsafe_code)]

pub mod cross_model;
pub mod reference;
pub mod semantic;
pub mod validator;

pub use cross_model::{
    CrossModelInput, CrossModelReport, CrossModelRule, CrossModelValidator, Cv001Rule, Cv002Rule,
    Cv003Rule, Cv004Rule, Cv005Rule, Cv006Rule, Cv007Rule, Cv008Rule, Cv009Rule, Cv010Rule,
    DecisionRuleView, DecisionView, EventRef, PetriPlaceView, PetriTransitionView, PetriView,
    TimedClockView, TlaView, UppaalView, UNMAPPED_BPMN_ACTIVITIES_EXTENSION,
};
pub use reference::{ReferenceIndex, ReferenceIntegrityReport};
pub use semantic::{SemanticRule, SemanticRuleSet, SemanticValidationReport};
pub use validator::{ValidationReport, Validator};

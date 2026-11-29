//! `abe-validator` — semantic rules, reference integrity, and Profile rules after Schema.
//!
//! Constraint (ABE-ENG-001 §5): this crate does **not** directly invoke external formal tools;
//! it only performs static semantic decisions and produces locatable diagnostics.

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

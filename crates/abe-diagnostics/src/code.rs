//! Diagnostic categories and diagnostic codes.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Diagnostic category (ABE-ENG-001 §10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCategory {
    /// Parse: input cannot be parsed according to the declared syntax.
    Parse,
    /// Structure: a field, type, enum, or version is invalid.
    Schema,
    /// Semantic: reference, state, action, or constraint semantics are invalid.
    Semantic,
    /// Mapping: the Backend does not support a feature, or a conversion incurs loss.
    Mapping,
    /// Cross-model: multiple model views contradict each other.
    CrossModel,
    /// Formal: counterexample, unknown, timeout, or tool failure.
    Formal,
    /// Compilation: unable to generate a compatible Runtime Contract.
    Compile,
    /// Evidence: missing evidence, unknown provenance, or integrity check failure.
    Evidence,
    /// Conformance: an execution trace deviates from the contract, or a verdict cannot be determined.
    Conformance,
    /// Integration: Adapter, external tool, or API interaction failure.
    Integration,
}

impl DiagnosticCategory {
    /// Look up a category from a code prefix.
    pub fn from_code_prefix(prefix: &str) -> Option<Self> {
        match prefix {
            "ABE-PARSE" => Some(DiagnosticCategory::Parse),
            "ABE-SCHEMA" => Some(DiagnosticCategory::Schema),
            "ABE-SEM" => Some(DiagnosticCategory::Semantic),
            "ABE-MAP" => Some(DiagnosticCategory::Mapping),
            "ABE-CROSS" => Some(DiagnosticCategory::CrossModel),
            "ABE-FORMAL" => Some(DiagnosticCategory::Formal),
            "ABE-COMP" => Some(DiagnosticCategory::Compile),
            "ABE-EVID" => Some(DiagnosticCategory::Evidence),
            "ABE-CONF" => Some(DiagnosticCategory::Conformance),
            "ABE-INT" => Some(DiagnosticCategory::Integration),
            _ => None,
        }
    }

    /// Diagnostic code prefix.
    pub fn code_prefix(&self) -> &'static str {
        match self {
            DiagnosticCategory::Parse => "ABE-PARSE",
            DiagnosticCategory::Schema => "ABE-SCHEMA",
            DiagnosticCategory::Semantic => "ABE-SEM",
            DiagnosticCategory::Mapping => "ABE-MAP",
            DiagnosticCategory::CrossModel => "ABE-CROSS",
            DiagnosticCategory::Formal => "ABE-FORMAL",
            DiagnosticCategory::Compile => "ABE-COMP",
            DiagnosticCategory::Evidence => "ABE-EVID",
            DiagnosticCategory::Conformance => "ABE-CONF",
            DiagnosticCategory::Integration => "ABE-INT",
        }
    }

    /// Machine-readable name (the Appendix B example uses `cross_model`).
    pub fn as_str(&self) -> &'static str {
        match self {
            DiagnosticCategory::Parse => "parse",
            DiagnosticCategory::Schema => "schema",
            DiagnosticCategory::Semantic => "semantic",
            DiagnosticCategory::Mapping => "mapping",
            DiagnosticCategory::CrossModel => "cross_model",
            DiagnosticCategory::Formal => "formal",
            DiagnosticCategory::Compile => "compile",
            DiagnosticCategory::Evidence => "evidence",
            DiagnosticCategory::Conformance => "conformance",
            DiagnosticCategory::Integration => "integration",
        }
    }
}

impl fmt::Display for DiagnosticCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Diagnostic code, for example `ABE-CROSS-004`.
///
/// The serialized form is the **string** `ABE-CROSS-004` (ABE-ENG-001 Appendix B),
/// not the `{category, number}` structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DiagnosticCode {
    category: DiagnosticCategory,
    number: u16,
}

impl Serialize for DiagnosticCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for DiagnosticCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        let (prefix, number) = raw
            .rsplit_once('-')
            .ok_or_else(|| serde::de::Error::custom(format!("invalid diagnostic code `{raw}`")))?;
        let category = DiagnosticCategory::from_code_prefix(prefix).ok_or_else(|| {
            serde::de::Error::custom(format!("unknown diagnostic code prefix `{prefix}`"))
        })?;
        let number: u16 = number.parse().map_err(|_| {
            serde::de::Error::custom(format!("invalid diagnostic code number in `{raw}`"))
        })?;
        Ok(DiagnosticCode { category, number })
    }
}

impl DiagnosticCode {
    /// Construct from a category and a number.
    pub fn new(category: DiagnosticCategory, number: u16) -> Self {
        Self { category, number }
    }

    /// Category.
    pub fn category(&self) -> DiagnosticCategory {
        self.category
    }

    /// Number.
    pub fn number(&self) -> u16 {
        self.number
    }
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{:03}", self.category.code_prefix(), self.number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_prefix_and_number() {
        let code = DiagnosticCode::new(DiagnosticCategory::CrossModel, 4);
        assert_eq!(code.to_string(), "ABE-CROSS-004");
    }

    #[test]
    fn category_prefixes_match_spec() {
        assert_eq!(DiagnosticCategory::Semantic.code_prefix(), "ABE-SEM");
        assert_eq!(DiagnosticCategory::Mapping.code_prefix(), "ABE-MAP");
        assert_eq!(DiagnosticCategory::Integration.code_prefix(), "ABE-INT");
    }

    #[test]
    fn serializes_as_plain_string() {
        let code = DiagnosticCode::new(DiagnosticCategory::CrossModel, 4);
        let json = serde_json::to_string(&code).expect("serialize");
        assert_eq!(json, "\"ABE-CROSS-004\"");
    }

    #[test]
    fn deserializes_from_plain_string() {
        let code: DiagnosticCode = serde_json::from_str("\"ABE-SCHEMA-001\"").expect("deserialize");
        assert_eq!(code, DiagnosticCode::new(DiagnosticCategory::Schema, 1));
    }

    #[test]
    fn rejects_unknown_prefix_and_malformed_number() {
        assert!(serde_json::from_str::<DiagnosticCode>("\"ABE-NOPE-001\"").is_err());
        assert!(serde_json::from_str::<DiagnosticCode>("\"ABE-SCHEMA-abc\"").is_err());
        assert!(serde_json::from_str::<DiagnosticCode>("\"no-dash\"").is_err());
    }
}

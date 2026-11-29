//! Diagnostic severity levels.

use serde::{Deserialize, Serialize};

/// Diagnostic severity level.
///
/// Order equals priority: a larger value is more severe. The `Error` level blocks gates (ABE-ENG-001 §10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Hint information.
    Hint,
    /// General information.
    Info,
    /// Warning; does not block but must be recorded.
    Warning,
    /// Error; blocks the current gate.
    Error,
}

impl Severity {
    /// Whether it blocks a gate.
    pub fn is_blocking(&self) -> bool {
        matches!(self, Severity::Error)
    }

    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Severity::Hint => "hint",
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_error_blocks() {
        assert!(Severity::Error.is_blocking());
        assert!(!Severity::Warning.is_blocking());
        assert!(Severity::Error > Severity::Warning);
    }
}

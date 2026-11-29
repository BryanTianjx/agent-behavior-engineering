//! Stable identifier `StableId`.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Maximum identifier length, to prevent resource amplification from untrusted input.
pub const MAX_STABLE_ID_LEN: usize = 200;

/// A globally unique, cross-model referenceable stable identifier.
///
/// Constraints (ABE-ARCH-001 §5.1):
/// - non-empty, with length not exceeding [`MAX_STABLE_ID_LEN`];
/// - character set limited to ASCII letters, digits, and `-` `_` `.` `:`;
/// - the `namespace:local` form is allowed, with namespaces separated by `:`.
///
/// Cross-model references are always based on `element_id` and never rely on display names.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StableId(String);

impl StableId {
    /// Construct and validate a stable identifier.
    pub fn new(raw: impl Into<String>) -> Result<Self> {
        let value = raw.into();
        validate(&value)?;
        Ok(Self(value))
    }

    /// Raw string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Namespace prefix (the `namespace` part of the `namespace:local` form).
    pub fn namespace(&self) -> Option<&str> {
        self.0.split_once(':').map(|(ns, _)| ns)
    }

    /// Local part with the namespace removed.
    pub fn local_part(&self) -> &str {
        match self.0.split_once(':') {
            Some((_, local)) => local,
            None => &self.0,
        }
    }
}

impl fmt::Display for StableId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for StableId {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        Self::new(s)
    }
}

fn validate(value: &str) -> Result<()> {
    if value.is_empty() {
        return Err(Error::InvalidId {
            value: value.to_string(),
            reason: "must not be empty",
        });
    }
    if value.len() > MAX_STABLE_ID_LEN {
        return Err(Error::InvalidId {
            value: value.to_string(),
            reason: "exceeds maximum length",
        });
    }
    if value.trim() != value {
        return Err(Error::InvalidId {
            value: value.to_string(),
            reason: "must not contain surrounding whitespace",
        });
    }
    for ch in value.chars() {
        let ok = ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':');
        if !ok {
            return Err(Error::InvalidId {
                value: value.to_string(),
                reason: "contains a character outside [A-Za-z0-9._:-]",
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_namespaced_identifier() {
        let id = StableId::new("state:WAITING_TOOL").expect("valid id");
        assert_eq!(id.namespace(), Some("state"));
        assert_eq!(id.local_part(), "WAITING_TOOL");
    }

    #[test]
    fn rejects_empty_and_illegal_characters() {
        assert!(StableId::new("").is_err());
        assert!(StableId::new("bad id").is_err());
        assert!(StableId::new("id/with/slash").is_err());
    }

    #[test]
    fn rejects_overlong_identifier() {
        let long = "a".repeat(MAX_STABLE_ID_LEN + 1);
        assert!(StableId::new(long).is_err());
    }
}

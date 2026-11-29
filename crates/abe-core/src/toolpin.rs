//! External tool version registration (Tool Lock Manifest).
//!
//! ABE-ENG-001 §4 / §11 require every external tool to have a **locked version**, a reproducible and verifiable installation method,
//! and the Adapter must be able to provide reproducibility metadata. To make the "registered version" the sole
//! source of truth, each Adapter reads `tools/<tool>/tool.lock.json` in the repository instead of
//! writing a literal (for example `"pinned"`) in code to pose as a version number.
//!
//! This module only provides **IO-free stable DTOs and validation rules**: file reading is the concrete Adapter's responsibility,
//! and the foundation layer takes on no external tool invocation logic (ABE-ENG-001 §5: `abe-core` is forbidden from taking on external
//! tool logic).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Schema identifier of the tool registration manifest.
pub const LOCK_SCHEMA: &str = "abe.toolpin/v1";

/// Placeholder version values considered "not truly pinned".
///
/// If these values appear in the `version` field, registration is incomplete; `ToolPin::validate` rejects them,
/// and the upper layer returns `None` (unknown version) accordingly; they **must not** be declared externally as a pinned version.
pub const PLACEHOLDER_VERSIONS: &[&str] = &[
    "",
    "pinned",
    "latest",
    "todo",
    "tbd",
    "unknown",
    "unregistered",
    "n/a",
];

/// A pinned registration of an external tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolPin {
    /// Manifest Schema identifier (must equal [`LOCK_SCHEMA`]).
    pub schema: String,
    /// Stable tool identifier, for example `tlc` / `alloy`.
    pub tool_id: String,
    /// Human-readable tool name.
    pub tool_name: String,
    /// Launcher name expected to resolve on `PATH`.
    pub launcher: String,
    /// Pinned version (**must not** be a placeholder value).
    pub version: String,
    /// Main class passed to the launcher when starting as a jar (for example `tlc2.TLC`).
    ///
    /// Only tools whose "launcher is a general runtime (`java`) + artifact is a jar" need this; registering it here
    /// instead of hard-coding it avoids letting `invocation` and the implementation's launch prefix drift apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_class: Option<String>,
    /// Release artifact (jar / binary package, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<ToolArtifact>,
    /// Runtime prerequisite, for example `java: ">=11"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub requirements: BTreeMap<String, String>,
    /// Description of the canonical invocation form (for documentation and manual review; not used for execution).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invocation: Option<String>,
}

/// External tool release artifact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolArtifact {
    /// Artifact filename.
    pub name: String,
    /// Reproducible download URL.
    pub url: String,
    /// Artifact size in bytes (if published upstream).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// Checksum; may be omitted when not published upstream, but in that case the install script must fail closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum: Option<ToolChecksum>,
}

/// Release artifact checksum.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolChecksum {
    /// Digest algorithm: `sha1` / `sha256` / `sha512`.
    pub algorithm: String,
    /// Digest value; `None` means **not yet pinned** (not published or not recorded upstream).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Checksum source (release page URL or note).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl ToolChecksum {
    /// Whether a usable checksum has been recorded.
    pub fn is_pinned(&self) -> bool {
        self.value
            .as_deref()
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    }
}

impl ToolPin {
    /// Validate whether the registration content constitutes a **genuine** version pin.
    ///
    /// Failure reasons are returned as strings so callers can record them in diagnostics or test assertions.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != LOCK_SCHEMA {
            return Err(format!(
                "unsupported tool pin schema `{}` (expected `{LOCK_SCHEMA}`)",
                self.schema
            ));
        }
        if self.tool_id.trim().is_empty() {
            return Err("tool_id must not be empty".to_string());
        }
        if self.launcher.trim().is_empty() {
            return Err(format!("{}: launcher must not be empty", self.tool_id));
        }
        if self
            .main_class
            .as_deref()
            .is_some_and(|main_class| main_class.trim().is_empty())
        {
            return Err(format!("{}: main_class must not be empty", self.tool_id));
        }
        let version = self.version.trim();
        if version.is_empty() {
            return Err(format!("{}: version must not be empty", self.tool_id));
        }
        if PLACEHOLDER_VERSIONS
            .iter()
            .any(|p| p.eq_ignore_ascii_case(version))
        {
            return Err(format!(
                "{}: version `{version}` is a placeholder, not a pinned version",
                self.tool_id
            ));
        }
        if let Some(artifact) = &self.artifact {
            if artifact.url.trim().is_empty() {
                return Err(format!(
                    "{}: artifact `{}` has no download url",
                    self.tool_id, artifact.name
                ));
            }
            if let Some(checksum) = &artifact.checksum {
                let algorithm = checksum.algorithm.to_ascii_lowercase();
                if !matches!(algorithm.as_str(), "sha1" | "sha256" | "sha512") {
                    return Err(format!(
                        "{}: unsupported checksum algorithm `{}`",
                        self.tool_id, checksum.algorithm
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether the artifact checksum is pinned (treated as unpinned when no artifact is registered).
    pub fn checksum_pinned(&self) -> bool {
        self.artifact
            .as_ref()
            .and_then(|a| a.checksum.as_ref())
            .map(ToolChecksum::is_pinned)
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(version: &str) -> ToolPin {
        ToolPin {
            schema: LOCK_SCHEMA.to_string(),
            tool_id: "tlc".to_string(),
            tool_name: "TLA+ TLC".to_string(),
            launcher: "tlc2".to_string(),
            version: version.to_string(),
            main_class: None,
            artifact: None,
            requirements: BTreeMap::new(),
            invocation: None,
        }
    }

    #[test]
    fn a_pinned_version_is_accepted() {
        let pin = pin("1.7.4");
        assert_eq!(pin.validate(), Ok(()));
        assert!(!pin.checksum_pinned());
    }

    #[test]
    fn placeholder_versions_are_rejected() {
        for placeholder in ["", "  ", "pinned", "PINNED", "latest", "unknown", "todo"] {
            let err = pin(placeholder)
                .validate()
                .expect_err("placeholder rejected");
            assert!(
                err.contains("placeholder") || err.contains("must not be empty"),
                "unexpected error for `{placeholder}`: {err}"
            );
        }
    }

    #[test]
    fn schema_must_match() {
        let mut pin = pin("1.7.4");
        pin.schema = "abe.toolpin/v2".to_string();
        assert!(pin.validate().is_err());
    }

    #[test]
    fn blank_main_class_is_rejected() {
        let mut pin = pin("1.7.4");
        pin.main_class = Some("  ".to_string());
        let err = pin.validate().expect_err("blank main class rejected");
        assert!(err.contains("main_class"), "unexpected error: {err}");

        pin.main_class = Some("tlc2.TLC".to_string());
        assert_eq!(pin.validate(), Ok(()));
    }

    #[test]
    fn checksum_must_use_a_known_algorithm() {
        let mut pin = pin("1.7.4");
        pin.artifact = Some(ToolArtifact {
            name: "tla2tools.jar".to_string(),
            url: "https://example.invalid/tla2tools.jar".to_string(),
            size_bytes: None,
            checksum: Some(ToolChecksum {
                algorithm: "md5".to_string(),
                value: Some("00".to_string()),
                source: None,
            }),
        });
        assert!(pin.validate().is_err());
    }

    #[test]
    fn checksum_with_value_is_reported_as_pinned() {
        let mut pin = pin("1.7.4");
        pin.artifact = Some(ToolArtifact {
            name: "tla2tools.jar".to_string(),
            url: "https://example.invalid/tla2tools.jar".to_string(),
            size_bytes: Some(1),
            checksum: Some(ToolChecksum {
                algorithm: "sha1".to_string(),
                value: Some("bee4a54f3ee3d4afc347c3240ec2d9e93b075104".to_string()),
                source: None,
            }),
        });
        assert!(pin.validate().is_ok());
        assert!(pin.checksum_pinned());
    }
}

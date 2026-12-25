//! Reading of external tool version registration (ABE-ENG-001 §4, §11).
//!
//! The sole source of truth for the version number is `tools/alloy/tool.lock.json` in the repository. This module embeds
//! and parses that file at **compile time** with `include_str!`, so there is no path that "hard-codes a version string in code";
//! if the manifest is missing, unparseable, or still a placeholder, `pinned_tool()` returns `None`,
//! and callers record `external_tool_version` as unknown — they **must not** fabricate a version number.

use std::sync::OnceLock;

use abe_core::toolpin::{ToolPin, LOCK_SCHEMA};

/// The Alloy version manifest in the repository (embedded at compile time so the version declaration carried by the binary matches the repository).
const LOCK_MANIFEST: &str = include_str!("../../../tools/alloy/tool.lock.json");

/// Explicit marker for an unregistered version (**not** a version number).
pub const UNREGISTERED_VERSION: &str = "unregistered";

static PINNED: OnceLock<Option<ToolPin>> = OnceLock::new();

fn load_lock_manifest(raw: &str) -> Option<ToolPin> {
    let pin: ToolPin = serde_json::from_str(raw).ok()?;
    if pin.schema != LOCK_SCHEMA {
        return None;
    }
    pin.validate().ok()?;
    Some(pin)
}

/// Return the registered Alloy version info; returns `None` when the registration is invalid.
pub fn pinned_tool() -> Option<&'static ToolPin> {
    PINNED
        .get_or_init(|| load_lock_manifest(LOCK_MANIFEST))
        .as_ref()
}

/// Registered version number (e.g. `6.2.0`); `None` when unregistered.
pub fn pinned_version() -> Option<&'static str> {
    pinned_tool().map(|pin| pin.version.as_str())
}

/// Registered launcher name (e.g. `java`); `None` when unregistered.
pub fn pinned_launcher() -> Option<&'static str> {
    pinned_tool().map(|pin| pin.launcher.as_str())
}

/// Registered artifact file name (e.g. `org.alloytools.alloy.dist.jar`); `None` when unregistered.
pub fn pinned_artifact_name() -> Option<&'static str> {
    pinned_tool()
        .and_then(|pin| pin.artifact.as_ref())
        .map(|artifact| artifact.name.as_str())
}

/// Registered artifact checksum algorithm (e.g. `sha256`); `None` when no artifact is registered.
pub fn pinned_checksum_algorithm() -> Option<&'static str> {
    pinned_tool()
        .and_then(|pin| pin.artifact.as_ref())
        .and_then(|artifact| artifact.checksum.as_ref())
        .map(|checksum| checksum.algorithm.as_str())
}

/// Registered artifact checksum value (lowercase hex); `None` when the checksum is not pinned.
///
/// This is the **only** place the expected artifact digest comes from: the lock manifest
/// is the single source of truth, so a digest literal cannot drift between the manifest,
/// the CI workflow and the runner.
pub fn pinned_checksum_value() -> Option<&'static str> {
    pinned_tool()
        .and_then(|pin| pin.artifact.as_ref())
        .and_then(|artifact| artifact.checksum.as_ref())
        .and_then(|checksum| checksum.value.as_deref())
}

/// Parse an alternative registration manifest with the same rules as the embedded one.
///
/// Used by the runner so that a *test double* can register its own artifact; the
/// repository manifest remains the default (and the only registration production uses).
pub fn tool_from_manifest(raw: &str) -> Option<ToolPin> {
    load_lock_manifest(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_manifest_is_a_valid_pin() {
        let pin = pinned_tool().expect("tools/alloy/tool.lock.json must be a valid pin");
        assert_eq!(pin.tool_id, "alloy");
        assert_eq!(pin.version, "6.2.0");
        assert_ne!(pin.version, UNREGISTERED_VERSION);
        // The launcher's `-jar` argument must come from the registered artifact, not from the model path handed to it.
        assert_eq!(pinned_launcher(), Some("java"));
        assert_eq!(
            pinned_artifact_name(),
            Some("org.alloytools.alloy.dist.jar")
        );
    }

    #[test]
    fn placeholder_versions_are_not_registered() {
        let raw = include_str!("../../../tools/alloy/tool.lock.json").replace("6.2.0", "pinned");
        assert!(load_lock_manifest(&raw).is_none());
    }

    #[test]
    fn malformed_manifest_is_not_registered() {
        assert!(load_lock_manifest("{}").is_none());
    }
}

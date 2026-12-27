//! Two ready-made implementations of the evidence payload repository.
//!
//! `integrity_digest` can only be verified by recomputing the digest of the payload bytes, so external entry points
//! (CLI / REST) must express explicitly "where the payload comes from". This module provides two minimal
//! adapters, to avoid each entry point re-implementing them:
//!
//! - [`DirectoryPayloadRepository`]: rooted at a local directory, resolving files by `payload_ref` (CLI);
//! - [`InlinePayloadRepository`]: the payload is passed in with the request, never touching the server filesystem (REST).
//!
//! Both **must not** treat "payload unavailable" as conformant: resolution failures and out-of-bounds paths all return `None`,
//! recorded by [`crate::ConformanceEngine::check_with_payloads`] as an `ABE-CONF-016` error.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::report::PayloadRepository;

/// A payload repository rooted at a directory.
///
/// `payload_ref` is resolved as a relative path within the root directory. Security constraint: only purely relative paths are accepted;
/// absolute paths and any `..` segments are treated as "payload unavailable"; the resolved path is then `canonicalize`d
/// to verify its real path still lies within the root directory, so even a symlink inside the root cannot point to bytes outside it —
/// bytes outside the root are out of scope for this check, and reading them would only make the check's conclusion false.
#[derive(Clone, Debug)]
pub struct DirectoryPayloadRepository {
    root: PathBuf,
}

impl DirectoryPayloadRepository {
    /// Construct a repository with `root` as the payload root directory.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The payload root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolve `payload_ref` to a path inside the root directory; out-of-bounds references return `None`.
    ///
    /// Lexical checks only catch `..` and absolute paths; symlinks are only revealed after `canonicalize`,
    /// so this code `canonicalize`s both the root and the resolved target, then requires
    /// the real path to be prefixed by the root. Any failure at any step (including a missing target or a read failure) is treated as
    /// "payload unavailable" and recorded by the engine as an `ABE-CONF-016` error.
    fn resolve(&self, payload_ref: &str) -> Option<PathBuf> {
        let relative = Path::new(payload_ref);
        if relative.as_os_str().is_empty() {
            return None;
        }
        let confined = relative
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir));
        if !confined {
            return None;
        }
        let root = self.root.canonicalize().ok()?;
        let resolved = root.join(relative).canonicalize().ok()?;
        if !resolved.starts_with(&root) {
            return None;
        }
        Some(resolved)
    }
}

impl PayloadRepository for DirectoryPayloadRepository {
    fn payload(&self, payload_ref: &str) -> Option<Vec<u8>> {
        let path = self.resolve(payload_ref)?;
        std::fs::read(path).ok()
    }
}

/// A repository where the payload is passed inline with the request.
///
/// Keys are `payload_ref` (compared verbatim against the reference declared in the evidence envelope), values are payload bytes.
/// This implementation never reads the filesystem, so it suits server-side use: external callers cannot use it to point at arbitrary paths.
#[derive(Clone, Debug, Default)]
pub struct InlinePayloadRepository {
    entries: BTreeMap<String, Vec<u8>>,
}

impl InlinePayloadRepository {
    /// An empty repository.
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert one payload; inserting the same `payload_ref` again returns the previous value.
    pub fn insert(
        &mut self,
        payload_ref: impl Into<String>,
        payload: impl Into<Vec<u8>>,
    ) -> Option<Vec<u8>> {
        self.entries.insert(payload_ref.into(), payload.into())
    }

    /// The number of loaded payloads.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no payloads at all.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl PayloadRepository for InlinePayloadRepository {
    fn payload(&self, payload_ref: &str) -> Option<Vec<u8>> {
        self.entries.get(payload_ref).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn directory_repository_reads_files_inside_the_root() {
        // Use this crate's Cargo.toml as a payload known to exist, to avoid depending on a temp directory.
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repository = DirectoryPayloadRepository::new(&root);
        let payload = repository
            .payload("Cargo.toml")
            .expect("Cargo.toml is readable from the package root");
        assert!(!payload.is_empty(), "payload bytes must not be empty");
    }

    /// A per-test private temp directory (not shared with other tests or concurrent processes).
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "abe-payload-repository-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp payload root is creatable");
        root
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn directory_repository_refuses_to_escape_the_root() {
        let root = temp_root("escape");
        std::fs::write(root.join("inside.json"), b"inside").expect("control payload is writable");
        let repository = DirectoryPayloadRepository::new(&root);
        assert_eq!(
            repository.payload("inside.json"),
            Some(b"inside".to_vec()),
            "a relative reference within the root directory must be readable (proving the root directory exists)"
        );
        for escaping in [
            "../secret.json",
            "payload/../../secret.json",
            "/etc/passwd",
            "",
        ] {
            assert!(
                repository.payload(escaping).is_none(),
                "out-of-bounds reference `{escaping}` must be treated as payload unavailable"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn directory_repository_refuses_symlinks_that_escape_the_root() {
        let base = temp_root("symlink");
        let root = base.join("root");
        std::fs::create_dir_all(root.join("payload")).expect("nested payload dir is creatable");
        let outside = base.join("outside.json");
        std::fs::write(&outside, b"outside bytes").expect("outside payload is writable");
        std::os::unix::fs::symlink(&outside, root.join("payload/tool-result.json"))
            .expect("symlink is creatable");

        let repository = DirectoryPayloadRepository::new(&root);
        assert!(
            repository.payload("payload/tool-result.json").is_none(),
            "a symlink pointing outside the root must be treated as payload unavailable, and must not read bytes outside the root"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn directory_repository_reports_absent_payloads_as_none() {
        let repository = DirectoryPayloadRepository::new("/tmp/abe-payload-root-does-not-exist");
        assert!(repository.payload("payload/tool-result.json").is_none());
    }

    #[test]
    fn inline_repository_matches_refs_verbatim() {
        let mut repository = InlinePayloadRepository::new();
        assert!(repository.is_empty());
        repository.insert(
            "payload/capability.json",
            b"{\"capability\":\"tool.read\"}".to_vec(),
        );
        assert_eq!(repository.len(), 1);
        assert_eq!(
            repository.payload("payload/capability.json"),
            Some(b"{\"capability\":\"tool.read\"}".to_vec())
        );
        assert!(
            repository.payload("./payload/capability.json").is_none(),
            "references must match verbatim, with no path normalization"
        );
    }
}

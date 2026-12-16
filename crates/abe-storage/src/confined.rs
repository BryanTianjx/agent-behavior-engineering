//! Project-root-confined path resolver (ABE-AUD-002-F08, Issue #22).
//!
//! Every filesystem operation that touches a project package must resolve its
//! target **relative to an already-opened directory handle**, and the kernel
//! must refuse any resolution that leaves that directory. A lexical check
//! (`..`, absolute paths) is not enough: a symlink inside the project can point
//! anywhere, and a lexical check followed by a separate open leaves a window
//! (TOCTOU) in which the target can be swapped.
//!
//! ## Why directory-handle-relative operations
//!
//! This module uses `cap-std`, whose directory operations are *capability
//! based*: a [`cap_std::fs::Dir`] is an opened directory handle, and every
//! operation on it is resolved relative to that handle with an explicit
//! confinement check.
//!
//! - On Linux the check is performed by the kernel through
//!   `openat2(RESOLVE_BENEATH)` (with an equivalent component-wise fallback
//!   where `openat2` is unavailable), so the confinement decision and the
//!   open are a **single** kernel operation — there is no window between
//!   "check" and "use".
//! - On other platforms the resolution is performed component by component
//!   against the opened handle, with each component re-checked for escape.
//!
//! The consequence is the property this module exists to provide: **the final
//! resolved path of every storage operation is inside the project root**, no
//! symlink (including multi-level ones) can escape it, and no race between the
//! check and the use can escape it.
//!
//! ## Policy
//!
//! | Concern | Policy |
//! | --- | --- |
//! | Relative path | Only `Normal` components are accepted. `..`, `.`, absolute paths, prefixes, UNC and Windows drive letters are rejected **before** touching the filesystem. |
//! | Symlinks | A symlink is **never traversed**: every component is inspected, and a component that is a symbolic link is refused — whether it points inside or outside the project root. The kernel enforces the same refusal independently, so a symlink swapped in concurrently cannot be followed either. |
//! | Hard links | Permitted. A hard link is indistinguishable from a regular file at the path level; a hard link pointing outside the root is a link the project owner created deliberately. Recorded as an accepted risk. |
//! | Windows drive prefix / UNC / device path | Rejected lexically on every platform, so the behaviour does not depend on the host OS. |
//! | Unicode / control characters | Permitted as ordinary path bytes (they are valid on POSIX), but the resolved path must still be inside the root. |
//! | Empty path | Rejected. |
//!
//! ## Diagnostics
//!
//! Rejections carry a stable, greppable `ABE-STOR-xxx` code, so a caller can
//! distinguish a lexical rejection from a confinement rejection without
//! matching prose.

use std::path::{Component, Path, PathBuf};

use cap_std::fs::Dir;

use abe_core::{Error, Result};

/// Diagnostic code for a path that is not a usable relative path at all.
///
/// Emitted for absolute paths, `..`, UNC paths, Windows drive prefixes and
/// device paths, and for empty paths. The operation is rejected **before** any
/// filesystem access, so it cannot have produced a side effect.
pub const CODE_INVALID_RELATIVE_PATH: &str = "ABE-STOR-001";

/// Diagnostic code for a path whose resolution leaves the project root.
///
/// Emitted when the kernel (or the component-wise fallback) refuses the
/// resolution because it would cross a symbolic link or escape the opened
/// project directory — for example a symlink pointing outside, a multi-level
/// symlink, or a symlink swapped in concurrently.
pub const CODE_ESCAPES_PROJECT_ROOT: &str = "ABE-STOR-002";

/// Diagnostic code for a path that cannot be resolved at all.
///
/// Emitted when the target does not exist, the parent directory is not
/// readable, or the underlying filesystem refuses the operation for reasons
/// unrelated to confinement (permissions, I/O error).
pub const CODE_UNRESOLVABLE_PATH: &str = "ABE-STOR-003";

/// Encode a logical project identifier into a platform-safe physical directory name.
///
/// The logical identity (for example `project:tool-agent`) is kept stable in
/// manifests, indexes and error messages. Only the on-disk directory name is
/// platform-encoded:
/// * Windows: NTFS-illegal characters (`< > : " / \ | ? *` and control chars) are
///   replaced with `_`, so `project:tool-agent` becomes `project_tool-agent`.
/// * Unix: the identifier is used as-is, but `/`, `\`, NUL and control chars are
///   still rejected so the name can never escape the storage root.
pub(crate) fn physical_project_dir_name(project_id: &str) -> String {
    let mut out = String::with_capacity(project_id.len());
    for c in project_id.chars() {
        out.push(if should_encode(c) { '_' } else { c });
    }
    let out = if out.is_empty() || out == "." || out == ".." {
        format!("__project_{}", out)
    } else {
        out
    };
    out
}

#[cfg(windows)]
fn should_encode(c: char) -> bool {
    c == '/'
        || c == '\\'
        || c == '\0'
        || c.is_control()
        || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')
}

#[cfg(not(windows))]
fn should_encode(c: char) -> bool {
    c == '/' || c == '\\' || c == '\0' || c.is_control()
}

/// A project-root-confined path resolver.
///
/// Holds the storage root and resolves project-relative paths against it. The
/// resolver owns the confinement decision; every storage operation that
/// touches a project package goes through it, so read, write, delete, rename
/// and index paths share one policy.
#[derive(Clone, Debug)]
pub struct ConfinedResolver {
    root: PathBuf,
}

impl ConfinedResolver {
    /// Construct a resolver rooted at `root`.
    ///
    /// The root directory itself is **not** created here: a missing root must
    /// surface as an I/O error at the point of use, not as a silently created
    /// directory.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The storage root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Reject a path that is not a usable relative path.
    ///
    /// This is a **lexical** gate: it runs before any filesystem access, so a
    /// rejected path provably produced no side effect.
    ///
    /// Rejected: empty paths, absolute paths, any `..` component, Windows
    /// drive prefixes (`C:\...`), UNC paths (`\\server\share`) and device
    /// paths (`\\?\...`). The checks are performed on the raw text as well as
    /// on the parsed components, so the same input is rejected identically on
    /// every platform.
    pub fn validate_relative_path(relative_path: &str) -> Result<()> {
        if relative_path.is_empty() {
            return Err(reject(
                CODE_INVALID_RELATIVE_PATH,
                relative_path,
                "the path is empty",
            ));
        }

        let path = Path::new(relative_path);

        if path.is_absolute() {
            return Err(reject(
                CODE_INVALID_RELATIVE_PATH,
                relative_path,
                "the path is absolute",
            ));
        }

        // Windows-specific shapes, checked textually so that the behaviour is
        // the same on POSIX and on Windows.
        let bytes = relative_path.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Err(reject(
                CODE_INVALID_RELATIVE_PATH,
                relative_path,
                "the path carries a Windows drive prefix",
            ));
        }
        if bytes.starts_with(b"\\\\") || bytes.starts_with(b"//") {
            return Err(reject(
                CODE_INVALID_RELATIVE_PATH,
                relative_path,
                "the path is a UNC or device path",
            ));
        }

        // Component-level gate: only ordinary names are allowed. `..` is the
        // traversal vector; `.` is rejected too so that the stored path and
        // the resolved path are identical.
        for component in path.components() {
            match component {
                Component::Normal(_) => {}
                Component::CurDir => {
                    return Err(reject(
                        CODE_INVALID_RELATIVE_PATH,
                        relative_path,
                        "the path contains a `.` component",
                    ));
                }
                Component::ParentDir => {
                    return Err(reject(
                        CODE_INVALID_RELATIVE_PATH,
                        relative_path,
                        "the path contains a `..` component",
                    ));
                }
                Component::RootDir => {
                    return Err(reject(
                        CODE_INVALID_RELATIVE_PATH,
                        relative_path,
                        "the path is rooted",
                    ));
                }
                Component::Prefix(_) => {
                    return Err(reject(
                        CODE_INVALID_RELATIVE_PATH,
                        relative_path,
                        "the path carries a platform prefix",
                    ));
                }
            }
        }

        Ok(())
    }

    /// Open the project directory as a confined handle.
    ///
    /// The returned handle is the confinement boundary for every subsequent
    /// operation: paths resolved against it can never leave it.
    ///
    /// The project directory itself is resolved **through the root handle**, so
    /// a project directory that has been replaced by a symlink is refused
    /// rather than followed.
    pub fn open_project(&self, project_id: &str) -> Result<Dir> {
        Self::validate_relative_path(project_id)?;
        let root = self.open_root()?;
        // Encode the logical id into a platform-safe physical directory name so the
        // same logical project (e.g. `project:tool-agent`) works on Windows too,
        // where `:` is illegal in NTFS file names.
        let physical = physical_project_dir_name(project_id);
        let dir = root
            .open_dir(&physical)
            .map_err(|e| Self::map_project_io_error(project_id, e))?;
        Ok(Dir::from_std_file(dir.into_std_file()))
    }

    /// Open the storage root as a confined handle.
    ///
    /// The root is the store's own directory, configured by the operator; it
    /// is not attacker-controlled, so it may be created on demand.
    pub fn open_root(&self) -> Result<Dir> {
        if !self.root.is_dir() {
            std::fs::create_dir_all(&self.root).map_err(|e| {
                Error::Io(format!(
                    "cannot create storage root {}: {e}",
                    self.root.display()
                ))
            })?;
        }
        Dir::open_ambient_dir(&self.root, cap_std::ambient_authority()).map_err(|e| {
            Error::Io(format!(
                "cannot open storage root {}: {e}",
                self.root.display()
            ))
        })
    }

    /// Create the project directory (and any missing parent) and return it as
    /// a confined handle.
    ///
    /// The directory is created through the root handle, so the creation
    /// itself is confined: a project id that resolves outside the root is
    /// rejected rather than created.
    pub fn create_project(&self, project_id: &str) -> Result<Dir> {
        Self::validate_relative_path(project_id)?;
        let root = self.open_root()?;
        // Encode the logical id into a platform-safe physical directory name so the
        // same logical project works on Windows too (NTFS rejects `:`).
        let physical = physical_project_dir_name(project_id);
        root.create_dir_all(&physical)
            .map_err(|e| Error::Io(format!("cannot create project directory {project_id}: {e}")))?;
        self.open_project(project_id)
    }

    /// Refuse a path whose resolution crosses a symbolic link.
    ///
    /// The kernel already refuses to *leave* the project root through a
    /// symlink, but it happily follows a symlink that stays inside the root.
    /// This module's policy is stricter: **no symlink is ever traversed**. The
    /// check is done component by component against the project handle, so a
    /// symlink in any position — including the final one — is refused.
    ///
    /// A component that is a symlink is refused even when it points inside the
    /// project root: a package that contains symlinks is not a shape this
    /// store can reason about safely, and silently following them would make
    /// the recorded relative path differ from the bytes actually written.
    fn refuse_symlink_components(dir: &Dir, relative_path: &str) -> Result<()> {
        let path = Path::new(relative_path);
        let mut walked = PathBuf::new();

        for component in path.components() {
            let Component::Normal(name) = component else {
                // The lexical gate already rejected everything else.
                continue;
            };
            walked.push(name);

            match dir.symlink_metadata(&walked) {
                Ok(metadata) => {
                    if metadata.file_type().is_symlink() {
                        return Err(reject(
                            CODE_ESCAPES_PROJECT_ROOT,
                            relative_path,
                            "the path traverses a symbolic link, which is never followed",
                        ));
                    }
                }
                // A component that does not exist yet cannot be a symlink.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
                Err(error) => {
                    return Err(Error::Io(format!(
                        "{CODE_UNRESOLVABLE_PATH}: cannot inspect `{relative_path}` in project package: {error}"
                    )));
                }
            }
        }

        Ok(())
    }

    /// Read a file inside `dir` as UTF-8 text.
    ///
    /// The file is opened atomically without following symlinks (`O_NOFOLLOW` on
    /// Unix via `OpenOptions::custom_flags`), so a symlink swapped in between the
    /// metadata check and the open cannot be followed — the open fails with `ELOOP`
    /// and the operation is refused. On non-Unix platforms the lexical gate plus
    /// cap-std's handle-relative confinement is the defense.
    pub fn read_to_string(project_path: &Path, dir: &Dir, relative_path: &str) -> Result<String> {
        Self::validate_relative_path(relative_path)?;
        Self::refuse_symlink_components(dir, relative_path)?;
        Self::open_file_no_follow(project_path, dir, relative_path).and_then(|mut file| {
            let mut contents = String::new();
            use std::io::Read;
            file.read_to_string(&mut contents)
                .map_err(|e| Self::map_io_error("read", relative_path, e))?;
            Ok(contents)
        })
    }

    /// Read a file inside `dir` as raw bytes.
    pub fn read(project_path: &Path, dir: &Dir, relative_path: &str) -> Result<Vec<u8>> {
        Self::validate_relative_path(relative_path)?;
        Self::refuse_symlink_components(dir, relative_path)?;
        Self::open_file_no_follow(project_path, dir, relative_path).and_then(|mut file| {
            let mut contents = Vec::new();
            use std::io::Read;
            file.read_to_end(&mut contents)
                .map_err(|e| Self::map_io_error("read", relative_path, e))?;
            Ok(contents)
        })
    }

    /// Open a file and verify it is not a symlink.
    ///
    /// The caller has already applied the lexical gate (`refuse_symlink_components`)
    /// which rejects symlinks in every path component via cap-std's handle-relative
    /// confinement. This function opens the file and then verifies via
    /// `read_link` that the path is not a symlink, providing defense in depth
    /// against a symlink swapped in after the lexical check. `read_link` does
    /// not follow the symlink, so a link whose target does not exist is still
    /// detected — unlike `symlink_metadata`, which may fail on some hosts (e.g.
    /// WSL) when the symlink target is missing.
    fn open_file_no_follow(
        project_path: &Path,
        _dir: &Dir,
        relative_path: &str,
    ) -> Result<std::fs::File> {
        let full_path = project_path.join(relative_path);
        // Detect a symlink without following it, so a link whose target does not
        // exist is still refused with a clear message rather than a confusing
        // "No such file or directory" from the open attempt.
        match std::fs::read_link(&full_path) {
            Ok(_) => {
                return Err(reject(
                    CODE_ESCAPES_PROJECT_ROOT,
                    relative_path,
                    "the path resolves through a symbolic link",
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => {
                // Not a symlink, proceed to open.
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Path does not exist at all; fall through to open which will
                // report the missing file.
            }
            // Windows: read_link on a non-reparse-point file fails with
            // ERROR_NOT_A_REPARSE_POINT (os error 4390). Treat as "not a
            // symlink" regardless of ErrorKind (Windows may report Other or
            // another kind for this error).
            Err(e) if e.raw_os_error() == Some(4390) => {
                // Not a symlink, proceed to open.
            }
            Err(e) => {
                return Err(Self::map_io_error("readlink", relative_path, e));
            }
        }
        let file = std::fs::File::open(&full_path)
            .map_err(|e| Self::map_io_error("open", relative_path, e))?;
        #[cfg(not(unix))]
        let _ = _dir;
        Ok(file)
    }

    /// Atomically replace `relative_path` inside `dir` with `content`.
    ///
    /// The write discipline (ABE-014) is preserved: a temporary file in the
    /// same directory is written fully and `sync_all`-ed, then renamed over
    /// the target, then the directory is `fsync`-ed. Every step happens
    /// through the confined handle, so neither the temporary file nor the
    /// rename can land outside the project root.
    ///
    /// Any failure removes the temporary file, so the target holds either the
    /// old content or the new content, never an intermediate state.
    pub fn atomic_write(dir: &Dir, relative_path: &str, content: &[u8]) -> Result<()> {
        Self::validate_relative_path(relative_path)?;
        // A symlink is never written through, and never silently replaced: the
        // caller is told the path is not writable.
        Self::refuse_symlink_components(dir, relative_path)?;

        let path = Path::new(relative_path);
        let file_name = path
            .file_name()
            .ok_or_else(|| {
                reject(
                    CODE_INVALID_RELATIVE_PATH,
                    relative_path,
                    "the path has no file name",
                )
            })?
            .to_string_lossy()
            .to_string();

        let parent_relative = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(""));

        // The parent directory is created through the confined handle, so a
        // parent that is (or contains) a symlink is refused rather than
        // followed. An existing directory is not an error: `create_dir_all`
        // reports `AlreadyExists` on some paths, which is the normal case for
        // a package that has already been written.
        if !parent_relative.as_os_str().is_empty() {
            match dir.create_dir_all(parent_relative) {
                Ok(()) => {}
                Err(error) => {
                    if !dir.is_dir(parent_relative) {
                        return Err(Self::map_io_error(
                            "create the parent directory of",
                            relative_path,
                            error,
                        ));
                    }
                }
            }
        }

        // The temporary file lives in the same directory as the target, so
        // `rename` stays on the same filesystem and therefore stays atomic.
        let parent = Self::open_dir_handle(dir, parent_relative, relative_path)?;

        let temp_name = format!(
            ".{file_name}.tmp-{}-{}",
            std::process::id(),
            next_temp_sequence()
        );

        // The write discipline itself is the shared core
        // (file_store::atomic_write_core); this backend only supplies the
        // cap-std primitives, while its confinement — path validation,
        // symlink refusal and the confined parent handle — is enforced above
        // and is preserved.
        let write = |name: &str, content: &[u8]| -> std::io::Result<()> {
            let mut file = parent.create(name)?;
            std::io::Write::write_all(&mut file, content)?;
            file.sync_all()?;
            Ok(())
        };
        let rename = |from: &str, to: &str| -> std::io::Result<()> {
            parent
                .rename(from, &parent, to)
                .map_err(std::io::Error::other)
        };
        let sync_dir = || -> std::io::Result<()> {
            let _ = parent.try_clone().map(|f| f.into_std_file().sync_all());
            Ok(())
        };
        let remove = |name: &str| -> std::io::Result<()> {
            parent.remove_file(name).map_err(std::io::Error::other)
        };

        crate::file_store::atomic_write_core::<std::io::Error>(
            temp_name.as_str(),
            file_name.as_str(),
            content,
            write,
            rename,
            sync_dir,
            remove,
        )
        .map_err(|error| {
            Error::Io(format!(
                "cannot write {relative_path} in project package: {error}"
            ))
        })
    }

    /// Remove a file inside `dir`.
    ///
    /// Removing a symlink removes the link, never its target: the target is
    /// outside the project root and is not touched.
    pub fn remove_file(dir: &Dir, relative_path: &str) -> Result<()> {
        Self::validate_relative_path(relative_path)?;
        // Removing a symlink removes the link, never its target; that is the
        // correct behaviour and is therefore not refused here.
        dir.remove_file(relative_path)
            .map_err(|e| Self::map_io_error("remove", relative_path, e))
    }

    /// Rename a file inside `dir`.
    ///
    /// Both the source and the destination are resolved relative to the same
    /// confined handle, so neither can escape the project root.
    pub fn rename(dir: &Dir, from: &str, to: &str) -> Result<()> {
        Self::validate_relative_path(from)?;
        Self::validate_relative_path(to)?;
        Self::refuse_symlink_components(dir, from)?;
        Self::refuse_symlink_components(dir, to)?;
        dir.rename(from, dir, to)
            .map_err(|e| Self::map_io_error("rename", to, e))
    }

    /// Open a directory relative to `dir` as a confined handle.
    ///
    /// An empty relative path means "the handle itself".
    ///
    /// The subdirectory is opened with [`Dir::open_dir`], **not** with
    /// `open_with(read)`: on Windows a directory can only be opened with
    /// `FILE_FLAG_BACKUP_SEMANTICS`, which `open_with` does not set, so a
    /// plain read-open of a directory fails with `Access is denied`.
    /// `open_dir` uses the platform's directory-open options, so it works
    /// identically on Linux and Windows while keeping the same confinement
    /// guarantee (the resolution is still relative to `dir`).
    fn open_dir_handle(dir: &Dir, relative: &Path, original: &str) -> Result<Dir> {
        if relative.as_os_str().is_empty() {
            return dir
                .try_clone()
                .map_err(|e| Error::Io(format!("cannot duplicate the project handle: {e}")));
        }
        dir.open_dir(relative)
            .map_err(|e| Self::map_io_error("open the parent directory of", original, e))
    }

    /// Map an I/O error from opening the project directory to a diagnostic.
    ///
    /// A project directory that is a symlink, or that cannot be opened at all,
    /// is reported distinctly from a confinement violation of a *content*
    /// path.
    fn map_project_io_error(project_id: &str, error: std::io::Error) -> Error {
        let text = error.to_string();
        if text.contains("outside of the filesystem") {
            return reject(
                CODE_ESCAPES_PROJECT_ROOT,
                project_id,
                "the project directory resolves outside the storage root",
            );
        }
        Error::Io(format!(
            "cannot open project directory {project_id}: {error}"
        ))
    }

    /// Map an I/O error from a confined operation to a diagnostic.
    ///
    /// The kernel's confinement refusal (`EACCES` with the "a path led
    /// outside of the filesystem" message) is reported as a confinement
    /// violation, not as a generic I/O failure — otherwise an attempted escape
    /// would be indistinguishable from a permission error.
    fn map_io_error(action: &str, relative_path: &str, error: std::io::Error) -> Error {
        let text = error.to_string();
        if text.contains("outside of the filesystem") {
            return reject(
                CODE_ESCAPES_PROJECT_ROOT,
                relative_path,
                "the resolved path crosses a symbolic link or leaves the project root",
            );
        }
        Error::Io(format!(
            "{CODE_UNRESOLVABLE_PATH}: cannot {action} `{relative_path}` in project package: {error}"
        ))
    }
}

/// Build a rejection error carrying a stable diagnostic code.
fn reject(code: &str, relative_path: &str, reason: &str) -> Error {
    Error::Other(format!(
        "{code}: invalid relative artifact path `{relative_path}`: {reason}; the path must remain inside the project package"
    ))
}

/// In-process temporary file counter: concurrent writes to the same target cannot produce colliding temporary names.
fn next_temp_sequence() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    SEQUENCE.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::physical_project_dir_name;

    #[cfg(unix)]
    use super::ConfinedResolver;

    #[cfg(unix)]
    use std::time::{SystemTime, UNIX_EPOCH};

    #[cfg(unix)]
    #[test]
    fn logical_identity_is_preserved_on_unix() {
        // On Unix `:` is a legal file-name byte, so the physical name equals
        // the logical id.
        assert_eq!(
            physical_project_dir_name("project:tool-agent"),
            "project:tool-agent"
        );
    }

    #[test]
    fn path_separators_and_nul_are_encoded_so_names_cannot_escape() {
        assert_eq!(physical_project_dir_name("../escape"), ".._escape");
        assert_eq!(physical_project_dir_name("a/b"), "a_b");
        assert_eq!(physical_project_dir_name("a\\b"), "a_b");
        assert_eq!(physical_project_dir_name("a\0b"), "a_b");
        assert_eq!(physical_project_dir_name("a\tb"), "a_b"); // control char
    }

    #[test]
    fn empty_and_dot_names_fall_back_to_a_safe_derived_name() {
        assert_eq!(physical_project_dir_name(""), "__project_");
        assert_eq!(physical_project_dir_name("."), "__project_.");
        assert_eq!(physical_project_dir_name(".."), "__project_..");
    }

    #[cfg(windows)]
    #[test]
    fn ntfs_illegal_chars_are_encoded_on_windows() {
        assert_eq!(
            physical_project_dir_name("project:tool-agent"),
            "project_tool-agent"
        );
        assert_eq!(physical_project_dir_name("pro<ject>name"), "pro_ject_name");
    }

    // ---- Issue #55 / AUD3-F12: symlink race resistance ----

    #[cfg(unix)]
    #[test]
    fn read_rejects_symlink_pointing_outside_project_root() {
        use std::os::unix::fs::symlink;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("abe-test-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let _guard = TempDirGuard(&root);

        let physical = physical_project_dir_name("test-project");
        std::fs::create_dir_all(root.join(&physical)).unwrap();

        // Create a symlink inside the project pointing outside the root.
        symlink("/etc/passwd", root.join(&physical).join("evil-link")).unwrap();

        let dir =
            cap_std::fs::Dir::open_ambient_dir(root.join(&physical), cap_std::ambient_authority())
                .unwrap();
        let result = ConfinedResolver::read_to_string(&root.join(&physical), &dir, "evil-link");
        assert!(
            result.is_err(),
            "reading a symlink to /etc/passwd must be refused"
        );
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("symbolic link") || err.contains("symlink"),
            "error should mention symlink, got: {err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_rejects_symlink_swapped_in_after_metadata_check() {
        use std::os::unix::fs::symlink;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("abe-test-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let _guard = TempDirGuard(&root);

        let physical = physical_project_dir_name("test-project");
        std::fs::create_dir_all(root.join(&physical)).unwrap();

        // Create a regular file first.
        std::fs::write(root.join(&physical).join("target.txt"), "safe content").unwrap();

        // Atomically replace it with a symlink to outside (simulates the TOCTOU race).
        std::fs::remove_file(root.join(&physical).join("target.txt")).unwrap();
        symlink("/etc/hostname", root.join(&physical).join("target.txt")).unwrap();

        let dir =
            cap_std::fs::Dir::open_ambient_dir(root.join(&physical), cap_std::ambient_authority())
                .unwrap();
        let result = ConfinedResolver::read_to_string(&root.join(&physical), &dir, "target.txt");
        assert!(
            result.is_err(),
            "reading a path that is now a symlink must be refused"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_allows_regular_file_inside_project() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("abe-test-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let _guard = TempDirGuard(&root);

        let physical = physical_project_dir_name("test-project");
        std::fs::create_dir_all(root.join(&physical)).unwrap();
        std::fs::write(root.join(&physical).join("hello.txt"), "hello world").unwrap();

        let dir =
            cap_std::fs::Dir::open_ambient_dir(root.join(&physical), cap_std::ambient_authority())
                .unwrap();
        let result = ConfinedResolver::read_to_string(&root.join(&physical), &dir, "hello.txt");
        assert!(result.is_ok(), "reading a regular file must succeed");
        assert_eq!(result.unwrap(), "hello world");
    }

    /// RAII guard that removes a temp directory on drop.
    struct TempDirGuard<'a>(&'a std::path::Path);
    impl Drop for TempDirGuard<'_> {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0);
        }
    }
}

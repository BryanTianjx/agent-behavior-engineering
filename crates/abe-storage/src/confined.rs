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
    /// The file is opened through the already-open directory handle with symlink
    /// following disabled, so neither the path resolution nor the final open can
    /// leave the project root and a symlink cannot be followed (including one
    /// swapped in concurrently). The `project_path` argument from the previous
    /// implementation (which enabled an ambient absolute open) is gone by design.
    pub fn read_to_string(dir: &Dir, relative_path: &str) -> Result<String> {
        Self::validate_relative_path(relative_path)?;
        Self::refuse_symlink_components(dir, relative_path)?;
        Self::open_file_no_follow(dir, relative_path).and_then(|mut file| {
            let mut contents = String::new();
            use std::io::Read;
            file.read_to_string(&mut contents)
                .map_err(|e| Self::map_io_error("read", relative_path, e))?;
            Ok(contents)
        })
    }

    /// Read a file inside `dir` as raw bytes.
    pub fn read(dir: &Dir, relative_path: &str) -> Result<Vec<u8>> {
        Self::validate_relative_path(relative_path)?;
        Self::refuse_symlink_components(dir, relative_path)?;
        Self::open_file_no_follow(dir, relative_path).and_then(|mut file| {
            let mut contents = Vec::new();
            use std::io::Read;
            file.read_to_end(&mut contents)
                .map_err(|e| Self::map_io_error("read", relative_path, e))?;
            Ok(contents)
        })
    }

    /// Open a file inside `dir` without following symlinks.
    ///
    /// The open is performed **relative to the already-open directory handle**
    /// (`Dir::open_with`), never through an ambient absolute path, and the final
    /// component is opened with symlink following disabled (`O_NOFOLLOW` on
    /// Unix). On Windows, cap-primitives opens with `follow=No` and then refuses
    /// a symlink via a post-open check; it does not set
    /// `FILE_FLAG_OPEN_REPARSE_POINT` and does not claim junction/other-reparse
    /// rejection here. Windows reparse-point confinement is therefore exercised
    /// only by the Windows-hosted positive test below; the Linux CI does not
    /// claim that negative coverage.
    ///
    /// `refuse_symlink_components` has already rejected any symlink in any
    /// component, and cap-std's confinement keeps the resolution inside `dir`,
    /// so a symlink swapped in after that check cannot be followed for the
    /// final component. Intermediate components are checked before the open;
    /// the kernel independently refuses a resolution that would leave `dir`.
    fn open_file_no_follow(dir: &Dir, relative_path: &str) -> Result<std::fs::File> {
        use cap_fs_ext::{FollowSymlinks, OpenOptions, OpenOptionsFollowExt};

        let mut options = OpenOptions::new();
        options.read(true);
        // Do not follow a symlink in the final component. Intermediate
        // components were checked by `refuse_symlink_components`; cap-std's
        // confinement still refuses any resolution that leaves `dir`.
        options.follow(FollowSymlinks::No);
        let file = dir
            .open_with(relative_path, &options)
            .map_err(|e| Self::map_io_error("open", relative_path, e))?;
        Ok(file.into_std())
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
        #[cfg(unix)]
        let is_symlink_loop = error.raw_os_error() == Some(40); // ELOOP
        #[cfg(windows)]
        let is_symlink_loop = false; // cap-primitives rejects reparse points explicitly
        if text.contains("outside of the filesystem") || is_symlink_loop {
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
    use super::ConfinedResolver;

    use std::path::PathBuf;
    #[cfg(unix)]
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::atomic::{AtomicU64, Ordering};
    #[cfg(unix)]
    use std::sync::Arc;
    #[cfg(unix)]
    use std::time::Duration;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[cfg(unix)]
    use std::os::unix::fs::symlink;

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

    // ---- Issue #55 / AUD3-F12 + REV-012: handle-relative, no-follow reads ----

    /// A throw-away storage root containing one project directory.
    struct TestProject {
        root: PathBuf,
        physical: String,
    }

    impl TestProject {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos();
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "abe-test-{label}-{}-{nanos}-{seq}",
                std::process::id()
            ));
            std::fs::create_dir_all(&root).unwrap();
            let physical = physical_project_dir_name("test-project");
            std::fs::create_dir_all(root.join(&physical)).unwrap();
            Self { root, physical }
        }

        fn dir(&self) -> cap_std::fs::Dir {
            cap_std::fs::Dir::open_ambient_dir(
                self.root.join(&self.physical),
                cap_std::ambient_authority(),
            )
            .unwrap()
        }

        fn path(&self, name: &str) -> PathBuf {
            self.root.join(&self.physical).join(name)
        }
    }

    impl Drop for TestProject {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[cfg(unix)]
    #[test]
    fn read_rejects_symlink_pointing_outside_project_root() {
        let project = TestProject::new("symlink-out");
        symlink("/etc/passwd", project.path("evil-link")).unwrap();

        let dir = project.dir();
        let err = ConfinedResolver::read_to_string(&dir, "evil-link").unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("ABE-STOR-002") && text.contains("symbolic link"),
            "symlink escape must be a confinement rejection, got: {text}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_rejects_symlink_pointing_inside_root() {
        // Policy: no symlink is traversed, even when its target stays inside
        // the root — the recorded path would not match the bytes read.
        let project = TestProject::new("symlink-in");
        std::fs::write(project.path("real.txt"), "inside").unwrap();
        symlink("real.txt", project.path("alias")).unwrap();

        let dir = project.dir();
        let err = ConfinedResolver::read_to_string(&dir, "alias").unwrap_err();
        assert!(
            err.to_string().contains("ABE-STOR-002"),
            "in-root symlink must still be refused, got: {err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_rejects_symlink_intermediate_component() {
        let project = TestProject::new("symlink-mid");
        std::fs::create_dir_all(project.root.join("outside")).unwrap();
        std::fs::write(project.root.join("outside/secret.txt"), "outside").unwrap();
        symlink(project.root.join("outside"), project.path("link")).unwrap();

        let dir = project.dir();
        let err = ConfinedResolver::read_to_string(&dir, "link/secret.txt").unwrap_err();
        assert!(
            err.to_string().contains("ABE-STOR-002"),
            "symlink in a path component must be refused, got: {err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_allows_regular_nested_file() {
        let project = TestProject::new("nested-ok");
        std::fs::create_dir_all(project.path("sub/deeper")).unwrap();
        std::fs::write(project.path("sub/deeper/ok.txt"), "nested content").unwrap();

        let dir = project.dir();
        assert_eq!(
            ConfinedResolver::read_to_string(&dir, "sub/deeper/ok.txt").unwrap(),
            "nested content"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_missing_file_is_unresolvable_not_skipped() {
        let project = TestProject::new("missing");
        let dir = project.dir();
        let err = ConfinedResolver::read_to_string(&dir, "missing.txt").unwrap_err();
        assert!(
            err.to_string().contains("ABE-STOR-003"),
            "a missing file must be an explicit I/O failure, got: {err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_directory_is_unresolvable() {
        let project = TestProject::new("directory");
        std::fs::create_dir_all(project.path("adir")).unwrap();
        let dir = project.dir();
        let err = ConfinedResolver::read_to_string(&dir, "adir").unwrap_err();
        assert!(
            err.to_string().contains("ABE-STOR-003"),
            "opening a directory as a file must fail explicitly, got: {err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_rejects_symlink_loop() {
        let project = TestProject::new("symlink-loop");
        symlink("loop", project.path("loop")).unwrap();

        let dir = project.dir();
        let err = ConfinedResolver::read_to_string(&dir, "loop").unwrap_err();
        assert!(
            err.to_string().contains("ABE-STOR-002") && err.to_string().contains("symbolic link"),
            "symlink loop must be a confinement rejection, got: {err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_bounded_replacement_race_never_returns_outside_content() {
        // Bounded regression canary, not a proof: the final component is swapped
        // between a regular file and a symlink to an outside file while reads
        // are in flight. The guarantee is the handle-relative no-follow open
        // (O_NOFOLLOW) plus cap-std confinement; this loop only catches a
        // regression that follows the swapped link. The loop runs for a bounded
        // window and asserts the switcher actually performed replacements, so
        // the test cannot pass without exercising the race.
        let project = TestProject::new("race");
        let outside = project.root.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let secret = outside.join("secret.txt");
        std::fs::write(&secret, b"OUTSIDE-SECRET").unwrap();
        let target = project.path("target.txt");
        std::fs::write(&target, b"REGULAR-CONTENT").unwrap();

        let stop = Arc::new(AtomicBool::new(false));
        let swaps = Arc::new(AtomicUsize::new(0));
        let stop_thread = Arc::clone(&stop);
        let swaps_thread = Arc::clone(&swaps);
        let target_thread = target.clone();
        let secret_thread = secret.clone();
        let tmp_thread = project.path("target.txt.switch");
        let switcher = std::thread::spawn(move || {
            // Replace atomically (write temp + rename) so a reader never sees a
            // partial or empty regular file; only the two full states exist.
            let mut as_symlink = false;
            while !stop_thread.load(Ordering::Relaxed) {
                let _ = std::fs::remove_file(&tmp_thread);
                if as_symlink {
                    let _ = symlink(&secret_thread, &tmp_thread);
                    let _ = std::fs::rename(&tmp_thread, &target_thread);
                    swaps_thread.fetch_add(1, Ordering::Relaxed);
                    as_symlink = false;
                } else {
                    let _ = std::fs::write(&tmp_thread, b"REGULAR-CONTENT");
                    let _ = std::fs::rename(&tmp_thread, &target_thread);
                    swaps_thread.fetch_add(1, Ordering::Relaxed);
                    as_symlink = true;
                }
                std::thread::sleep(Duration::from_micros(200));
            }
            let _ = std::fs::remove_file(&tmp_thread);
        });

        let dir = project.dir();
        let started = std::time::Instant::now();
        let mut reads = 0usize;
        while started.elapsed() < Duration::from_millis(100) || reads < 500 {
            if let Ok(content) = ConfinedResolver::read_to_string(&dir, "target.txt") {
                assert_eq!(
                    content, "REGULAR-CONTENT",
                    "a swapped-in symlink must never be followed"
                );
            }
            reads += 1;
        }
        let swaps_during = swaps.load(Ordering::Relaxed);
        assert!(
            swaps_during > 0,
            "the bounded race must actually swap the target during the read loop (swaps={swaps_during})"
        );

        stop.store(true, Ordering::Relaxed);
        switcher.join().unwrap();
        let _ = std::fs::remove_file(&target);
        std::fs::write(&target, b"REGULAR-CONTENT").unwrap();
        assert_eq!(
            ConfinedResolver::read_to_string(&dir, "target.txt").unwrap(),
            "REGULAR-CONTENT"
        );
    }

    #[cfg(windows)]
    #[test]
    fn read_rejects_junction_pointing_outside_project_root() {
        // Windows negative path (AC-1): a directory junction (reparse point)
        // pointing outside the project root must be refused with ABE-STOR-002,
        // and the outside target bytes must remain unchanged. Junctions are
        // created with `mklink /J`, which does not require admin or developer
        // mode; if neither a junction nor a directory symlink can be created we
        // panic rather than skip, so the gap cannot silently disappear.
        let project = TestProject::new("junction-out");
        let outside = project.root.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let secret = outside.join("secret.txt");
        std::fs::write(&secret, b"OUTSIDE-JUNCTION-SECRET").unwrap();

        let link = project.path("junction-out");
        let created = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .output()
            .expect("run mklink /J");
        let mut link_created = created.status.success();
        if !link_created {
            // Fallback: directory symlink (needs developer mode/admin).
            #[cfg(windows)]
            let sym = std::os::windows::fs::symlink_dir(&link, &outside);
            link_created = matches!(sym, Ok(()));
        }
        assert!(
            link_created,
            "could not create junction/symlink for the negative test: {}",
            String::from_utf8_lossy(&created.stderr)
        );

        let dir = project.dir();
        let err = ConfinedResolver::read_to_string(&dir, "junction-out").unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("ABE-STOR-002"),
            "junction escape must be a confinement rejection, got: {text}"
        );
        assert!(
            !text.contains("OUTSIDE-JUNCTION-SECRET"),
            "must never return outside content through a junction: {text}"
        );

        // Positive control: outside bytes unchanged and still readable.
        assert_eq!(
            std::fs::read_to_string(&secret).unwrap(),
            "OUTSIDE-JUNCTION-SECRET"
        );

        // Positive control 2: the junction is live and really resolves outside
        // the root (read ambiently, bypassing confinement). Without this the
        // negative test above could pass vacuously against a dead link.
        let ambient = std::fs::read_to_string(project.path("junction-out/secret.txt"))
            .expect("junction must resolve outside the root when read ambiently");
        assert_eq!(ambient, "OUTSIDE-JUNCTION-SECRET");

        // Cleanup: remove the reparse point before dropping the project.
        let _ = std::fs::remove_dir(&link);
    }

    /// P2-2 regression: the existing junction test reads the junction *root*
    /// as a file, which fails for a partly accidental reason (a directory
    /// cannot be opened as a file, so a mutant that skipped the lexical
    /// refusal would still surface `ABE-STOR-003`). This test reads a *file*
    /// reached through the junction, so the rejection must come from the
    /// confinement walk itself rather than from directory-as-file semantics.
    #[cfg(windows)]
    #[test]
    fn read_rejects_junction_to_outside_file_through_lexical_walk() {
        let project = TestProject::new("junction-file");
        let outside = project.root.join("outside-file");
        std::fs::create_dir_all(&outside).unwrap();
        let secret = outside.join("payload.txt");
        std::fs::write(&secret, b"OUTSIDE-JUNCTION-FILE-SECRET").unwrap();

        let link = project.path("junction-file");
        let created = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .output()
            .expect("run mklink /J");
        let mut link_created = created.status.success();
        if !link_created {
            #[cfg(windows)]
            let sym = std::os::windows::fs::symlink_dir(&link, &outside);
            link_created = matches!(sym, Ok(()));
        }
        assert!(
            link_created,
            "could not create junction/symlink for the negative test: {}",
            String::from_utf8_lossy(&created.stderr)
        );

        let dir = project.dir();
        // Read a FILE *through* the junction, not the junction itself.
        let err = ConfinedResolver::read_to_string(&dir, "junction-file/payload.txt").unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("ABE-STOR-002"),
            "reading a file through a junction-to-outside must be ABE-STOR-002, got: {text}"
        );
        assert!(
            !text.contains("OUTSIDE-JUNCTION-FILE-SECRET"),
            "must never return outside file content through a junction: {text}"
        );

        // Positive control: the same bytes are readable ambiently, so the
        // negative cannot pass against a dead or truncated link.
        assert_eq!(
            std::fs::read_to_string(&secret).unwrap(),
            "OUTSIDE-JUNCTION-FILE-SECRET"
        );

        let _ = std::fs::remove_dir(&link);
    }

    /// Creates a Windows directory junction (reparse point) pointing at
    /// `outside`, falling back to a directory symlink when `mklink /J` is not
    /// available. Returns the link path and whether a link was created.
    ///
    /// The caller must assert the link was created: a silently missing link
    /// would make every negative test below pass vacuously.
    ///
    /// The hazards these tests guard are real: a scratch probe on native
    /// Windows (2026-12-20) showed that an UNCONFINED `std::fs::write` through
    /// such a junction creates the file outside the project root
    /// (`OUTSIDE_GAINED_FILE=true`, `OUTSIDE_BYTES=ATTACKER-CONTENT`). The
    /// negative assertions below are therefore not vacuous.
    ///
    /// Note that a junction escape is blocked by MORE THAN ONE independent
    /// layer: this module's lexical component walk (`ABE-STOR-002`),
    /// cap-primitives' parent-directory creation (`ABE-STOR-003`) and
    /// cap-primitives' confined open (`ABE-STOR-002`). Removing any single
    /// layer still refuses the escape (verified by mutation on 2026-12-20), so
    /// the assertions are written against the security property rather than
    /// one specific layer.
    #[cfg(windows)]
    fn create_junction_to_outside(
        project: &TestProject,
        link_name: &str,
        outside: &std::path::Path,
    ) -> std::path::PathBuf {
        let link = project.path(link_name);
        let created = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(outside)
            .output()
            .expect("run mklink /J");
        let mut link_created = created.status.success();
        if !link_created {
            let sym = std::os::windows::fs::symlink_dir(&link, outside);
            link_created = matches!(sym, Ok(()));
        }
        assert!(
            link_created,
            "could not create junction/symlink for the negative test: {}",
            String::from_utf8_lossy(&created.stderr)
        );
        link
    }

    #[cfg(windows)]
    #[test]
    fn read_allows_regular_file_through_handle_on_windows() {
        // Windows positive path: a regular file is read through the handle with
        // symlink following disabled. Reparse-point refusal is delegated to
        // cap-std/cap-primitives (FILE_FLAG_OPEN_REPARSE_POINT + reparse tag
        // check) and to the pre-open component walk; exercising a junction or
        // symlink here requires developer mode/admin privileges, so this
        // Linux-hosted CI run does not claim that negative coverage.
        let project = TestProject::new("windows-regular");
        std::fs::write(project.path("hello.txt"), "hello").unwrap();
        let dir = project.dir();
        assert_eq!(
            ConfinedResolver::read_to_string(&dir, "hello.txt").unwrap(),
            "hello"
        );
    }

    /// F03 gap (Windows write side): writing a file *through* a junction that
    /// points outside the project root must be refused fail-closed, and the
    /// outside target must not gain any bytes.
    ///
    /// The read side of the same escape is already covered by
    /// `read_rejects_junction_to_outside_file_through_lexical_walk`; this test
    /// covers the write side, which had no Windows negative coverage.
    #[cfg(windows)]
    #[test]
    fn write_rejects_junction_pointing_outside_project_root() {
        let project = TestProject::new("junction-write");
        let outside = project.root.join("outside-write");
        std::fs::create_dir_all(&outside).unwrap();
        let secret = outside.join("secret.txt");
        std::fs::write(&secret, b"OUTSIDE-JUNCTION-WRITE-SECRET").unwrap();

        let link = create_junction_to_outside(&project, "junction-write", &outside);

        let dir = project.dir();
        let err =
            ConfinedResolver::atomic_write(&dir, "junction-write/new.txt", b"ATTACKER-CONTENT")
                .unwrap_err();
        let text = err.to_string();
        // The refusal may come from any of the independent confinement layers
        // (this module's lexical component walk, cap-primitives' parent
        // directory creation, or cap-primitives' confined open). The assertion
        // is therefore on the SECURITY PROPERTY, not on one specific layer:
        // the write is refused and the outside target is untouched.
        assert!(
            text.contains("ABE-STOR-002") || text.contains("ABE-STOR-003"),
            "writing through a junction-to-outside must be a confinement rejection, got: {text}"
        );
        assert!(
            !text.contains("ATTACKER-CONTENT"),
            "the rejected write must not echo the injected content: {text}"
        );

        // The outside target must be untouched: no new file, original bytes intact.
        assert!(
            !outside.join("new.txt").exists(),
            "a write through a junction-to-outside must not create a file outside the project root"
        );
        assert_eq!(
            std::fs::read_to_string(&secret).unwrap(),
            "OUTSIDE-JUNCTION-WRITE-SECRET",
            "the outside file bytes must remain unchanged"
        );

        // Positive control: the junction really resolves outside the root, so
        // the negative above cannot have passed against a dead link.
        let ambient = std::fs::read_to_string(project.path("junction-write/secret.txt"))
            .expect("junction must resolve outside the root when read ambiently");
        assert_eq!(ambient, "OUTSIDE-JUNCTION-WRITE-SECRET");

        let _ = std::fs::remove_dir(&link);
    }

    /// F03 gap (Windows delete side): deleting a file *through* a junction that
    /// points outside the project root must not delete the outside file.
    ///
    /// `remove_file` deliberately does not refuse symlink components (removing
    /// a link must remove the link, never its target), so the confinement for
    /// the delete side is enforced by the confined handle itself. This test
    /// pins that the outside target survives.
    #[cfg(windows)]
    #[test]
    fn delete_rejects_junction_pointing_outside_project_root() {
        let project = TestProject::new("junction-delete");
        let outside = project.root.join("outside-delete");
        std::fs::create_dir_all(&outside).unwrap();
        let secret = outside.join("secret.txt");
        std::fs::write(&secret, b"OUTSIDE-JUNCTION-DELETE-SECRET").unwrap();

        let link = create_junction_to_outside(&project, "junction-delete", &outside);

        let dir = project.dir();
        let outcome = ConfinedResolver::remove_file(&dir, "junction-delete/secret.txt");

        // Whether the delete is refused or succeeds *on the link itself*, the
        // outside target must survive. A deletion of the outside file is the
        // failure this test exists to catch.
        if let Ok(()) = outcome {
            // Removing a path through the junction may remove the link, never
            // the target; that is acceptable only if the target still exists.
            assert!(
                secret.exists(),
                "deleting through a junction-to-outside must never delete the outside file"
            );
        } else {
            let text = outcome.unwrap_err().to_string();
            assert!(
                text.contains("ABE-STOR-002") || text.contains("ABE-STOR-003"),
                "a refused delete must be a confinement rejection, got: {text}"
            );
        }
        // Whether the delete is refused or succeeds on the link itself, the
        // outside target must survive. That is the property under test.

        // Positive control: the outside bytes survive and are still readable.
        assert!(
            secret.exists(),
            "the outside file must still exist after the delete attempt"
        );
        assert_eq!(
            std::fs::read_to_string(&secret).unwrap(),
            "OUTSIDE-JUNCTION-DELETE-SECRET",
            "the outside file bytes must remain unchanged"
        );

        // Positive control 2: the junction really resolves outside the root.
        let ambient = std::fs::read_to_string(project.path("junction-delete/secret.txt"))
            .expect("junction must resolve outside the root when read ambiently");
        assert_eq!(ambient, "OUTSIDE-JUNCTION-DELETE-SECRET");

        let _ = std::fs::remove_dir(&link);
    }

    /// F03 gap (Windows rename side): renaming a file *through* a junction that
    /// points outside the project root must not move the outside file.
    ///
    /// `rename` refuses symlink components lexically; this test pins that the
    /// outside target is neither moved nor duplicated.
    #[cfg(windows)]
    #[test]
    fn rename_rejects_junction_pointing_outside_project_root() {
        let project = TestProject::new("junction-rename");
        let outside = project.root.join("outside-rename");
        std::fs::create_dir_all(&outside).unwrap();
        let secret = outside.join("secret.txt");
        std::fs::write(&secret, b"OUTSIDE-JUNCTION-RENAME-SECRET").unwrap();

        let link = create_junction_to_outside(&project, "junction-rename", &outside);

        let dir = project.dir();
        let outcome = ConfinedResolver::rename(
            &dir,
            "junction-rename/secret.txt",
            "junction-rename/renamed.txt",
        );

        // The outside file must still exist under its original name, with its
        // original bytes. A move of the outside file is the failure this test
        // exists to catch.
        assert!(
            secret.exists(),
            "renaming through a junction-to-outside must not move the outside file"
        );
        assert_eq!(
            std::fs::read_to_string(&secret).unwrap(),
            "OUTSIDE-JUNCTION-RENAME-SECRET",
            "the outside file bytes must remain unchanged"
        );
        match outcome {
            Ok(()) => assert!(
                !outside.join("renamed.txt").exists(),
                "renaming through a junction-to-outside must not create a file outside the project root"
            ),
            Err(err) => {
                let text = err.to_string();
                assert!(
                    text.contains("ABE-STOR-002") || text.contains("ABE-STOR-003"),
                    "a refused rename must be a confinement rejection, got: {text}"
                );
            }
        }

        // Positive control: the junction really resolves outside the root.
        let ambient = std::fs::read_to_string(project.path("junction-rename/secret.txt"))
            .expect("junction must resolve outside the root when read ambiently");
        assert_eq!(ambient, "OUTSIDE-JUNCTION-RENAME-SECRET");

        let _ = std::fs::remove_dir(&link);
    }
}

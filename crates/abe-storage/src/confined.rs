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
//!
//! ## Platform divergence
//!
//! The confinement *policy* is identical on every platform; the *mechanism* is
//! not, and this table states what is actually enforced:
//!
//! | Property | Linux | Windows |
//! | --- | --- | --- |
//! | Confinement decision | `openat2(RESOLVE_BENEATH)` — one kernel operation, no check/use window | component-wise walk performed by `cap-primitives`, one component at a time |
//! | Symlink in the final component | refused by `O_NOFOLLOW` | refused by `FILE_FLAG_OPEN_REPARSE_POINT` (set by `cap-primitives` for `follow(No)`) plus an explicit reparse-attribute check on the opened handle |
//! | Other reparse point (junction, mount point) | not applicable | refused by the same reparse-attribute check |
//! | Directory flush after an atomic rename | `fsync` on the directory handle — the rename is **durable** | not performed — the rename is **atomic**, but *not* durable across a power loss (see `DIRECTORY_FLUSH_SUPPORTED`) |
//!
//! The Windows column describes enforced behaviour, not an aspiration. A
//! reparse point is never traversed on Windows, but the guarantee comes from
//! the component-wise walk plus the explicit reparse check, not from a single
//! kernel operation as on Linux.
//!
//! ## Known limitations
//!
//! - A SQLite database cannot be opened through a directory handle on Windows
//!   (there is no `/proc/self/fd`); the ambient open is recorded explicitly
//!   instead of being hidden — see `crate::sqlite_index`.
//! - A *mount point* inside the project package is refused on Unix by the
//!   device-boundary check in `refuse_cross_device_components`. The Windows
//!   standard library offers no equivalent device information, so the same
//!   check is not performed there.
//! - A SQLite database opened through a handle-derived path keeps the parent
//!   directory handle open for the lifetime of the connection, because SQLite
//!   re-opens the journal/WAL files through that path when it writes.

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

/// Diagnostic code for a storage root that is itself a symbolic link.
///
/// Emitted by [`ConfinedResolver::open_root`] when the configured storage
/// root is a symbolic link (or, on Windows, any reparse point). A symlinked
/// root would redirect the *whole* store outside the configured location, so
/// the store refuses to operate at all rather than operating somewhere else.
pub const CODE_ROOT_IS_SYMLINK: &str = "ABE-STOR-004";

/// Platform capability: is the parent directory flushed after an atomic
/// rename?
///
/// On Unix the parent directory is `fsync`\ ed after the rename, so the new
/// directory entry survives a power loss: the atomic write is durable. On
/// Windows there is no way to flush a directory handle with the safe standard
/// and `cap-std` APIs (`FlushFileBuffers` needs write access that cannot be
/// requested for a directory handle), so the rename is **atomic** but *not*
/// durable across a power loss.
///
/// Code that claims durability must check this constant instead of assuming
/// the guarantee holds everywhere.
pub const DIRECTORY_FLUSH_SUPPORTED: bool = cfg!(unix);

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
        // The project directory is opened *without following a symlink*: a
        // project directory that has been replaced by a symlink is refused
        // rather than followed, even when the symlink points back inside the
        // root.
        let dir = open_directory_no_follow(&root, &physical).map_err(|error| match error {
            Error::Io(message) => Error::Io(format!(
                "cannot open project directory {project_id}: {message}"
            )),
            other => other,
        })?;
        Ok(dir)
    }

    /// Open the storage root as a confined handle.
    ///
    /// This is the **one sanctioned ambient acquisition** in the crate: the
    /// storage root is the store's own directory, configured by the operator.
    /// Everything that follows is relative to a directory handle:
    ///
    /// 1. the nearest existing ancestor of the root is opened (ambient
    ///    authority, because the ancestor is outside the store);
    /// 2. the missing part of the root path is **created relative to that
    ///    handle**, so the creation cannot land outside the ancestor;
    /// 3. the root itself is opened relative to the ancestor **without
    ///    following a symlink**.
    ///
    /// A root that is a symbolic link (or, on Windows, any reparse point) is
    /// refused with [`CODE_ROOT_IS_SYMLINK`]: a symlinked root would
    /// redirect the entire store outside the configured location, so the
    /// store refuses to operate at all instead of operating somewhere else.
    pub fn open_root(&self) -> Result<Dir> {
        let (ancestor, relative) = self.root_components()?;
        if relative.as_os_str().is_empty() {
            // The root is `/` or `.`: there is nothing to create and no
            // final component that could be a symlink.
            return ancestor
                .try_clone()
                .map_err(|e| Error::Io(format!("cannot duplicate the storage root handle: {e}")));
        }
        // The root is opened *before* anything is created, so that a root
        // that already exists — including a symlinked one — is classified
        // instead of being reported as a creation failure.
        match ancestor.open_with(&relative, &no_follow_directory_options()) {
            Ok(file) => Self::root_from_opened_file(file, &relative),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                ancestor.create_dir_all(&relative).map_err(|e| {
                    Error::Io(format!(
                        "cannot create storage root {}: {e}",
                        self.root.display()
                    ))
                })?;
                Self::open_root_handle(&ancestor, &relative)
            }
            Err(error) => Err(Self::classify_root_error(&relative, error)),
        }
    }

    /// Open the storage root as a confined handle, without creating it.
    ///
    /// Same confinement as [`ConfinedResolver::open_root`] — including the
    /// refusal of a symlinked root — but a root that does not exist is an
    /// error instead of something to create. Read-only operations use this so
    /// that listing a store never creates a directory.
    pub fn open_existing_root(&self) -> Result<Dir> {
        let (ancestor, relative) = self.root_components()?;
        if relative.as_os_str().is_empty() {
            return ancestor
                .try_clone()
                .map_err(|e| Error::Io(format!("cannot duplicate the storage root handle: {e}")));
        }
        Self::open_root_handle(&ancestor, &relative)
    }

    /// The ancestor handle of the storage root and the path of the root
    /// relative to that ancestor.
    ///
    /// The root is always opened *relative to its parent*, so that the final
    /// component of the root path can be checked: a root that is a symbolic
    /// link is refused instead of being followed.
    fn root_components(&self) -> Result<(Dir, PathBuf)> {
        let root = &self.root;
        let Some(name) = root.file_name() else {
            // The root is `/` or `.`: there is no final component, so there
            // is nothing that could be a symlink.
            let dir = Dir::open_ambient_dir(root, cap_std::ambient_authority()).map_err(|e| {
                Error::Io(format!("cannot open storage root {}: {e}", root.display()))
            })?;
            return Ok((dir, PathBuf::new()));
        };
        let parent = root
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let (ancestor, mut relative) = Self::open_existing_ancestor(parent)?;
        relative.push(name);
        Ok((ancestor, relative))
    }

    /// Open the nearest existing ancestor of `path` and report the part of
    /// `path` that does not exist yet.
    ///
    /// The ancestor is opened with ambient authority: it is by definition
    /// outside the store. Everything that is created afterwards is created
    /// *relative* to that handle.
    fn open_existing_ancestor(path: &Path) -> Result<(Dir, PathBuf)> {
        let mut relative = PathBuf::new();
        let mut current = path.to_path_buf();
        loop {
            match Dir::open_ambient_dir(&current, cap_std::ambient_authority()) {
                Ok(dir) => return Ok((dir, relative)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    let Some(name) = current.file_name() else {
                        return Err(Error::Io(format!(
                            "cannot open storage root {}: {error}",
                            path.display()
                        )));
                    };
                    let mut next = PathBuf::from(name);
                    next.push(&relative);
                    relative = next;
                    current = current
                        .parent()
                        .filter(|parent| !parent.as_os_str().is_empty())
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| PathBuf::from("."));
                }
                Err(error) => {
                    return Err(Error::Io(format!(
                        "cannot open storage root {}: {error}",
                        path.display()
                    )))
                }
            }
        }
    }

    /// Open the storage root relative to its ancestor handle, refusing a root
    /// that is a symlink or reparse point.
    fn open_root_handle(ancestor: &Dir, relative: &Path) -> Result<Dir> {
        let file = ancestor
            .open_with(relative, &no_follow_directory_options())
            .map_err(|error| Self::classify_root_error(relative, error))?;
        Self::root_from_opened_file(file, relative)
    }

    /// Turn an opened root handle into a directory handle, refusing a
    /// reparse point.
    fn root_from_opened_file(file: cap_std::fs::File, relative: &Path) -> Result<Dir> {
        if is_reparse_point(&file) {
            return Err(reject(
                CODE_ROOT_IS_SYMLINK,
                &relative.display().to_string(),
                "the storage root is a reparse point, which is never followed",
            ));
        }
        Ok(Dir::from_std_file(file.into_std()))
    }

    /// Classify a failure to open the storage root.
    fn classify_root_error(relative: &Path, error: std::io::Error) -> Error {
        if is_symlink_refusal(&error) {
            return reject(
                CODE_ROOT_IS_SYMLINK,
                &relative.display().to_string(),
                "the storage root is a symbolic link, which is never followed",
            );
        }
        Error::Io(format!("cannot open storage root: {error}"))
    }

    /// Open a directory by path, creating the missing part of the path
    /// relative to the nearest existing ancestor.
    ///
    /// This is the entry point for operator-configured directories that are
    /// *not* the storage root — for example the directory that holds a SQLite
    /// database, or the parent directory of a free-standing atomic write. The
    /// final component is allowed to be a symlink here: the caller owns that
    /// path, and the returned handle is the confinement boundary for
    /// everything that follows.
    pub fn open_directory(path: &Path) -> Result<Dir> {
        let (ancestor, relative) = Self::open_existing_ancestor(path)?;
        if !relative.as_os_str().is_empty() {
            ancestor.create_dir_all(&relative).map_err(|e| {
                Error::Io(format!("cannot create directory {}: {e}", path.display()))
            })?;
        }
        if relative.as_os_str().is_empty() {
            return ancestor
                .try_clone()
                .map_err(|e| Error::Io(format!("cannot duplicate the directory handle: {e}")));
        }
        ancestor
            .open_dir(&relative)
            .map_err(|e| Error::Io(format!("cannot open directory {}: {e}", path.display())))
    }

    /// Open an existing directory by path, without creating anything.
    ///
    /// A missing directory is an error: the caller asked for an existing
    /// location and silently creating it would change the meaning of the
    /// request.
    pub fn open_existing_directory(path: &Path) -> Result<Dir> {
        Dir::open_ambient_dir(path, cap_std::ambient_authority())
            .map_err(|e| Error::Io(format!("cannot open directory {}: {e}", path.display())))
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

    /// Refuse a path that crosses a filesystem boundary inside the package.
    ///
    /// A directory that is mounted (or bind-mounted) inside the project
    /// package makes the bytes on the far side of the mount reachable through
    /// a path that is lexically inside the package. The kernel's
    /// `openat2(RESOLVE_BENEATH)` does not refuse a mount point (that would
    /// need `RESOLVE_NO_XDEV`), so the store performs the check itself: every
    /// component must live on the same filesystem as the package root.
    ///
    /// On Windows the standard library exposes no device information, so the
    /// check is not performed there; the Windows confinement guarantee is the
    /// reparse-point refusal, not a device check.
    #[cfg(unix)]
    fn refuse_cross_device_components(dir: &Dir, relative_path: &str) -> Result<()> {
        use cap_fs_ext::OsMetadataExt;

        let base = dir.metadata(".").map_err(|error| {
            Self::map_io_error("inspect the project package", relative_path, error)
        })?;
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
                    if metadata.dev() != base.dev() {
                        return Err(reject(
                            CODE_ESCAPES_PROJECT_ROOT,
                            relative_path,
                            "the path crosses a filesystem boundary (a mount point), which is never traversed",
                        ));
                    }
                }
                // A component that does not exist yet cannot be a mount point.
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

    /// Windows has no device information in the standard library, so the
    /// mount-point boundary is not enforced there.
    #[cfg(not(unix))]
    fn refuse_cross_device_components(_dir: &Dir, _relative_path: &str) -> Result<()> {
        Ok(())
    }

    /// Refuse a path that is not safe to resolve inside the package.
    ///
    /// Combines the symlink refusal with the filesystem-boundary refusal.
    fn refuse_unsafe_components(dir: &Dir, relative_path: &str) -> Result<()> {
        Self::refuse_symlink_components(dir, relative_path)?;
        Self::refuse_cross_device_components(dir, relative_path)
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
        Self::refuse_unsafe_components(dir, relative_path)?;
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
        Self::refuse_unsafe_components(dir, relative_path)?;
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
    /// (`Dir::open_with`), never through an ambient absolute path, and the
    /// final component is opened with symlink following disabled.
    ///
    /// The Windows reparse strategy of this crate is explicit:
    ///
    /// - `cap-primitives` maps `follow(No)` to `FILE_FLAG_OPEN_REPARSE_POINT`,
    ///   so the final component is opened **as the reparse point itself**, never
    ///   as its target;
    /// - the opened handle is then checked against
    ///   `FILE_ATTRIBUTE_REPARSE_POINT`, and a symlink, a junction or any
    ///   other reparse point is refused with `ABE-STOR-002`.
    ///
    /// The refusal therefore does not depend on how the platform reports
    /// reparse points through the standard library's `is_symlink`. On Unix the
    /// same guarantee comes from `O_NOFOLLOW`; there are no other reparse
    /// points there, and a mount point is refused by the device-boundary check.
    ///
    /// `refuse_unsafe_components` has already rejected any symlink in any
    /// component, and cap-std's confinement keeps the resolution inside `dir`,
    /// so a symlink swapped in after that check cannot be followed for the
    /// final component. Intermediate components are checked before the open;
    /// the platform independently refuses a resolution that would leave `dir`.
    fn open_file_no_follow(dir: &Dir, relative_path: &str) -> Result<std::fs::File> {
        use cap_fs_ext::{FollowSymlinks, OpenOptions, OpenOptionsFollowExt};

        let mut options = OpenOptions::new();
        options.read(true);
        // Do not follow a symlink in the final component. Intermediate
        // components were checked by `refuse_unsafe_components`; cap-std's
        // confinement still refuses any resolution that leaves `dir`.
        options.follow(FollowSymlinks::No);
        let file = dir
            .open_with(relative_path, &options)
            .map_err(|e| Self::map_io_error("open", relative_path, e))?;
        if is_reparse_point(&file) {
            return Err(reject(
                CODE_ESCAPES_PROJECT_ROOT,
                relative_path,
                "the path resolves to a reparse point, which is never followed",
            ));
        }
        Ok(file.into_std())
    }

    /// Atomically replace `relative_path` inside `dir` with `content`.
    ///
    /// The write discipline (ABE-014) is preserved: a temporary file in the
    /// same directory is written fully and `sync_all`-ed, then renamed over
    /// the target, then the directory is flushed. Every step happens through
    /// the confined handle, so neither the temporary file nor the rename can
    /// land outside the project root.
    ///
    /// Any failure removes the temporary file, so the target holds either the
    /// old content or the new content, never an intermediate state.
    ///
    /// **Durability**: the directory flush that makes the new directory entry
    /// survive a power loss is performed on Unix only — see
    /// `DIRECTORY_FLUSH_SUPPORTED`. On Windows the replacement is atomic
    /// (a reader sees the old or the new content, never a partial one), but
    /// the directory entry is not flushed, so the replacement is not durable
    /// across a power loss.
    pub fn atomic_write(dir: &Dir, relative_path: &str, content: &[u8]) -> Result<()> {
        Self::validate_relative_path(relative_path)?;
        // A symlink is never written through, and never silently replaced: the
        // caller is told the path is not writable. A path that crosses a
        // filesystem boundary is refused for the same reason.
        Self::refuse_unsafe_components(dir, relative_path)?;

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

        // The write discipline itself is the shared core
        // (file_store::atomic_write_in_dir); this backend only supplies the
        // cap-std primitives, while its confinement — path validation,
        // symlink refusal and the confined parent handle — is enforced above
        // and is preserved.
        crate::file_store::atomic_write_in_dir(&parent, file_name.as_str(), content).map_err(
            |error| {
                Error::Io(format!(
                    "cannot write {relative_path} in project package: {error}"
                ))
            },
        )
    }

    /// Remove a file inside `dir`.
    ///
    /// Removing a symlink removes the link, never its target: the target is
    /// outside the project root and is not touched.
    ///
    /// A path that crosses a filesystem boundary (a mount point inside the
    /// package) *is* refused: the file on the far side of the mount is not
    /// part of the package, so deleting it would be an escape.
    pub fn remove_file(dir: &Dir, relative_path: &str) -> Result<()> {
        Self::validate_relative_path(relative_path)?;
        // Removing a symlink removes the link, never its target; that is the
        // correct behaviour and is therefore not refused here.
        Self::refuse_cross_device_components(dir, relative_path)?;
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
        Self::refuse_unsafe_components(dir, from)?;
        Self::refuse_unsafe_components(dir, to)?;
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

/// Open options that open a directory (or a file) without following a
/// symlink in the final component.
///
/// On Unix this is `O_NOFOLLOW`; on Windows `cap-primitives` maps
/// `follow(No)` to `FILE_FLAG_OPEN_REPARSE_POINT`, so the final component
/// is opened as the reparse point itself and never as its target.
/// `maybe_dir(true)` adds `FILE_FLAG_BACKUP_SEMANTICS` on Windows, which is
/// what makes opening a directory possible at all.
fn no_follow_directory_options() -> cap_fs_ext::OpenOptions {
    use cap_fs_ext::{FollowSymlinks, OpenOptions, OpenOptionsFollowExt, OpenOptionsMaybeDirExt};

    let mut options = OpenOptions::new();
    options.read(true);
    options.follow(FollowSymlinks::No);
    options.maybe_dir(true);
    options
}

/// Open a subdirectory relative to `dir`, without following a symlink.
///
/// A subdirectory that is a symlink (or, on Windows, a reparse point) is
/// refused: the store never traverses a symlink, so the recorded relative
/// path always designates the bytes that were actually used.
pub(crate) fn open_directory_no_follow(dir: &Dir, relative_path: &str) -> Result<Dir> {
    let file = dir
        .open_with(relative_path, &no_follow_directory_options())
        .map_err(|error| {
            if is_symlink_refusal(&error) {
                reject(
                    CODE_ESCAPES_PROJECT_ROOT,
                    relative_path,
                    "the directory is a symbolic link, which is never followed",
                )
            } else {
                ConfinedResolver::map_io_error("open the directory", relative_path, error)
            }
        })?;
    if is_reparse_point(&file) {
        return Err(reject(
            CODE_ESCAPES_PROJECT_ROOT,
            relative_path,
            "the directory is a reparse point, which is never followed",
        ));
    }
    Ok(Dir::from_std_file(file.into_std()))
}

/// Is this I/O error the refusal of a symlink in the final component?
///
/// Unix reports `ELOOP` (40) for `O_NOFOLLOW` on a symlink; Windows reports
/// `ERROR_STOPPED_ON_SYMLINK` (1271) for `FILE_FLAG_OPEN_REPARSE_POINT` on
/// a symlink or junction.
fn is_symlink_refusal(error: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        error.raw_os_error() == Some(40) // ELOOP
    }
    #[cfg(windows)]
    {
        error.raw_os_error() == Some(1271) // ERROR_STOPPED_ON_SYMLINK
            || error.raw_os_error() == Some(681) // 评审 P1-01-D：Windows 打开符号链接根返回 OS error 681，必须映射为 ABE-STOR-004
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = error;
        false
    }
}

/// Is the opened handle a reparse point (a symlink, a junction or any other
/// reparse point) rather than the object it points at?
///
/// This is the explicit Windows reparse strategy of this crate: every
/// no-follow open is checked against the reparse attribute, so the refusal
/// does not depend on how the platform reports reparse points through the
/// standard library's `is_symlink`.
#[cfg(windows)]
fn is_reparse_point(file: &cap_std::fs::File) -> bool {
    use cap_fs_ext::OsMetadataExt;

    /// `FILE_ATTRIBUTE_REPARSE_POINT`.
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

    file.metadata()
        .map(|metadata| metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
        .unwrap_or(false)
}

/// On Unix there are no reparse points: a symlink is refused by the kernel
/// (`O_NOFOLLOW`) and a mount point is refused by the device-boundary check.
#[cfg(not(windows))]
fn is_reparse_point(_file: &cap_std::fs::File) -> bool {
    false
}

/// Build a rejection error carrying a stable diagnostic code.
fn reject(code: &str, relative_path: &str, reason: &str) -> Error {
    Error::Other(format!(
        "{code}: invalid relative artifact path `{relative_path}`: {reason}; the path must remain inside the project package"
    ))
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

    // ---- The lexical gate (validate_relative_path): `..`, absolute paths and
    // non-POSIX shapes are refused with ABE-STOR-001 before any filesystem
    // access, on every platform ----

    #[test]
    fn validate_relative_path_rejects_parent_directory_traversal() {
        for escaping in [
            "../secret.txt",
            "models/../../secret.txt",
            "..",
            "../",
            "a/../../b",
        ] {
            let error = ConfinedResolver::validate_relative_path(escaping).unwrap_err();
            assert!(
                error.to_string().contains("ABE-STOR-001"),
                "`{escaping}` must be rejected as a traversal, got: {error}"
            );
        }
    }

    #[test]
    fn validate_relative_path_rejects_absolute_paths() {
        for escaping in ["/etc/passwd", "/tmp/secret.txt", "/"] {
            let error = ConfinedResolver::validate_relative_path(escaping).unwrap_err();
            assert!(
                error.to_string().contains("ABE-STOR-001"),
                "`{escaping}` must be rejected as absolute, got: {error}"
            );
        }
    }

    #[test]
    fn validate_relative_path_rejects_windows_shapes_on_every_platform() {
        for escaping in [
            r"C:\Windows\evil.txt",
            "C:/Windows/System32/evil.txt",
            r"\\server\share\evil.txt",
            r"\\?\C:\Windows\evil.txt",
            r"\\.\C:\Windows\evil.txt",
            "//server/share/evil.txt",
        ] {
            let error = ConfinedResolver::validate_relative_path(escaping).unwrap_err();
            assert!(
                error.to_string().contains("ABE-STOR-001"),
                "`{escaping}` must be rejected as a Windows shape, got: {error}"
            );
        }
    }

    #[test]
    fn validate_relative_path_rejects_empty_and_curdir_components() {
        // `""` is rejected up front; `"."` yields a single `CurDir` component
        // which the component gate refuses. (An internal `.` such as in
        // `"a/./b"` is normalized away by the path parser itself and resolves
        // to the same directory, so it cannot escape the root.)
        for invalid in ["", "."] {
            let error = ConfinedResolver::validate_relative_path(invalid).unwrap_err();
            assert!(
                error.to_string().contains("ABE-STOR-001"),
                "`{invalid}` must be rejected, got: {error}"
            );
        }
    }

    #[test]
    fn validate_relative_path_accepts_ordinary_relative_paths() {
        for valid in [
            "models/canonical-ir.json",
            "sub/deep/ok.txt",
            "requirements/requirements.yaml",
            "artifact.bin",
        ] {
            ConfinedResolver::validate_relative_path(valid).unwrap_or_else(|error| {
                panic!("`{valid}` must be accepted as a relative path, got: {error}")
            });
        }
    }
}

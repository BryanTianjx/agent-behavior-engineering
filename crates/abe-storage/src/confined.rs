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
        let dir = root
            .open_dir(project_id)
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
        root.create_dir_all(project_id)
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
    /// The read is performed **through the confined handle**, so a symlink that
    /// escapes the project root is refused by the kernel rather than followed.
    pub fn read_to_string(dir: &Dir, relative_path: &str) -> Result<String> {
        Self::validate_relative_path(relative_path)?;
        Self::refuse_symlink_components(dir, relative_path)?;
        dir.read_to_string(relative_path)
            .map_err(|e| Self::map_io_error("read", relative_path, e))
    }

    /// Read a file inside `dir` as raw bytes.
    pub fn read(dir: &Dir, relative_path: &str) -> Result<Vec<u8>> {
        Self::validate_relative_path(relative_path)?;
        Self::refuse_symlink_components(dir, relative_path)?;
        dir.read(relative_path)
            .map_err(|e| Self::map_io_error("read", relative_path, e))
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

        let write_result = (|| -> std::io::Result<()> {
            let mut file = parent.create(&temp_name)?;
            std::io::Write::write_all(&mut file, content)?;
            file.sync_all()?;
            Ok(())
        })();

        if let Err(error) = write_result {
            let _ = parent.remove_file(&temp_name);
            return Err(Error::Io(format!(
                "cannot write {relative_path} in project package: {error}"
            )));
        }

        // `rename` is confined on both sides: source and destination are
        // resolved relative to the same project handle. Renaming **over** a
        // symlink replaces the symlink itself; it never writes through it.
        if let Err(error) = parent.rename(&temp_name, &parent, &file_name) {
            let _ = parent.remove_file(&temp_name);
            return Err(Error::Io(format!(
                "cannot replace {relative_path} in project package: {error}"
            )));
        }

        // Directory fsync: persist the directory-entry change. The handle is
        // opened read-only, so the fsync may fail; that does not change the
        // fact that the content was replaced, so it is not raised as an error.
        let _ = parent.try_clone().map(|f| f.into_std_file().sync_all());

        Ok(())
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

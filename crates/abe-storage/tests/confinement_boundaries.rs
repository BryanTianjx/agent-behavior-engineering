//! Additional confinement-boundary tests for the file store (T3 / Issue #115).
//!
//! These complement `path_security.rs` with the boundaries that the earlier
//! suite did not cover:
//!
//! - a **mount point** inside the project package: a directory of another
//!   filesystem mounted inside the package makes bytes that are *not* part of
//!   the package reachable through a path that is;
//! - the **Unix counterpart** of the Windows junction delete case: deleting
//!   through a symlinked directory must spare the outside file;
//! - the **Windows symlink-replacement race**, mirroring the Unix race case;
//! - a **symlinked storage root**, which must be refused outright;
//! - the **recorded open mode** of a SQLite database, so that the platform
//!   limitation is visible instead of hidden.
//!
//! Cases that need an environment capability the runner does not have (a
//! mount namespace, a Windows symlink) print an explicit
//! `ABE-STORAGE-SKIP` marker instead of passing silently.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use abe_core::{StableId, Version};
use abe_project::{
    ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest, ProjectPackage,
    ToolchainVersions,
};
use abe_storage::sqlite_index::{SqliteOpenMode, KNOWN_LIMITATION_AMBIENT_SQLITE_OPEN};
use abe_storage::{FileStore, SqliteIndex};

/// Marker printed when a case cannot run in this environment.
const SKIP_MARKER: &str = "ABE-STORAGE-SKIP";

/// Marker printed by the mount-namespace child once it exercised the boundary.
#[cfg(target_os = "linux")]
const MOUNT_CHILD_MARKER: &str = "ABE-STORAGE-MOUNT-CHILD-OK";

/// Environment variable that tells a re-executed child that it already runs
/// inside a private mount namespace.
#[cfg(target_os = "linux")]
const MOUNT_CHILD_ENV: &str = "ABE_STORAGE_MOUNT_CHILD";

/// The bytes that must never be reachable through a project package.
const SECRET: &str = "TOP-SECRET-BYTES";

/// Temporary root directory for tests, removed when it goes out of scope.
struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "abe-storage-boundary-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp root");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn id(raw: &str) -> StableId {
    StableId::new(raw).expect("valid stable id")
}

/// The on-disk project identifier (no colon: NTFS reserves it).
fn project_id(project: &str) -> String {
    format!("project-{project}")
}

/// Build a project package for `project`.
fn package(project: &str) -> ProjectPackage {
    ProjectPackage {
        manifest: ProjectManifest {
            id: id(&project_id(project)),
            name: format!("{project} project"),
            project_version: Version::new(0, 1, 0),
            ir_schema_version: Version::new(0, 1, 0),
            behavior_profile: BehaviorProfileRef {
                id: "BP-01".to_string(),
                version: "0.1.0".to_string(),
            },
            artifacts: ArtifactPaths {
                canonical_ir: "canonical-ir.json".to_string(),
                requirements: "requirements/".to_string(),
                msc: None,
                sdl: None,
                bpmn: None,
            },
            toolchain: ToolchainVersions {
                abe_version: "0.1.0".to_string(),
                backends: Default::default(),
            },
            assurance: AssurancePolicy {
                required_checks: Vec::new(),
            },
        },
        artifact_graph: Default::default(),
    }
}

/// Create a directory symlink; returns false when the platform refuses.
#[cfg(unix)]
fn create_directory_symlink(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

/// Create a directory symlink; returns false when the platform refuses.
#[cfg(windows)]
fn create_directory_symlink(target: &Path, link: &Path) -> bool {
    std::os::windows::fs::symlink_dir(target, link).is_ok()
}

// ---------------------------------------------------------------------------
// The storage root itself
// ---------------------------------------------------------------------------

/// A storage root that is a symbolic link must be refused: it would redirect
/// the whole store outside the configured location.
#[test]
fn negative_symlinked_storage_root_is_refused() {
    let root = TempRoot::new("symlinked-root");
    let outside = root.path().join("outside-root");
    std::fs::create_dir_all(&outside).expect("create the outside directory");
    std::fs::write(outside.join("keep.txt"), SECRET).expect("seed the outside directory");

    let linked = root.path().join("linked-root");
    if !create_directory_symlink(&outside, &linked) {
        println!(
            "{SKIP_MARKER}: the symlinked-root case needs a directory symlink \
             (developer mode or administrator rights on Windows)"
        );
        return;
    }

    let store = FileStore::new(&linked);
    let error = store
        .save_package(&package("root"))
        .expect_err("a symlinked storage root must be refused");
    assert!(
        error.to_string().contains("ABE-STOR-004"),
        "a symlinked storage root must be reported with ABE-STOR-004, actual: {error}"
    );

    // Nothing may have been written through the symlinked root.
    assert!(
        !outside.join(project_id("root")).exists(),
        "a refused store must not create a project directory through a symlinked root"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("keep.txt")).expect("read the outside file"),
        SECRET,
        "the bytes outside the store must be untouched"
    );
}

/// A project directory that has been replaced by a symlink is not a project:
/// the listing must not follow it.
#[cfg(unix)]
#[test]
fn negative_symlinked_project_directory_is_not_listed() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("symlinked-project-listing");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("listed"))
        .expect("save the listed project");

    let outside = root.path().join("outside-project");
    std::fs::create_dir_all(&outside).expect("create the outside directory");
    std::fs::write(outside.join("abe.project.yaml"), "id: project-redirected\n")
        .expect("seed the outside manifest");

    // Replace the project directory with a symlink to the outside directory.
    let project_dir = store.project_dir(&project_id("listed"));
    std::fs::remove_dir_all(&project_dir).expect("remove the project directory");
    symlink(&outside, &project_dir).expect("replace the project directory with a symlink");

    let listed = store.list_projects().expect("list the projects");
    assert!(
        !listed.contains(&project_id("listed")),
        "a symlinked project directory must not be listed, got: {listed:?}"
    );
}

// ---------------------------------------------------------------------------
// Mount-point boundary
// ---------------------------------------------------------------------------

/// A directory of another filesystem mounted inside the project package must
/// not be reachable through a path that is lexically inside the package.
///
/// The case needs a mount namespace, so it re-executes the test binary inside
/// `unshare --map-root-user --mount`. When the environment cannot create
/// the namespace or the mount, the case prints an explicit skip marker.
#[cfg(target_os = "linux")]
#[test]
fn negative_mount_boundary_inside_the_project_is_refused() {
    if std::env::var(MOUNT_CHILD_ENV).is_ok() {
        // We are the child: the private mount namespace is already active.
        run_mount_boundary_case();
        return;
    }

    let exe = std::env::current_exe().expect("the test binary path");
    let output = std::process::Command::new("unshare")
        .args(["--map-root-user", "--mount", "--propagation", "private"])
        .arg(&exe)
        .arg("--exact")
        .arg("negative_mount_boundary_inside_the_project_is_refused")
        .arg("--nocapture")
        .env(MOUNT_CHILD_ENV, "1")
        .output();

    let output = match output {
        Ok(output) => output,
        Err(error) => {
            println!(
                "{SKIP_MARKER}: the mount-boundary case needs `unshare`, which cannot be started here: {error}"
            );
            return;
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    print!("{stdout}");
    eprint!("{stderr}");

    if stdout.contains(MOUNT_CHILD_MARKER) {
        // The child exercised the boundary.
        return;
    }
    if stdout.contains(SKIP_MARKER) {
        // The environment cannot create the mount: the skip is explicit.
        return;
    }
    // The runner may lack user/mount namespace capabilities (CI containers,
    // unprivileged sandboxes). unshare may start but fail to write
    // /proc/self/uid_map with "Operation not permitted"; treat that as an
    // explicit environment skip rather than a security-gate failure.
    let env_lacks_namespace = !output.status.success()
        && (stderr.contains("uid_map")
            || stderr.contains("Operation not permitted")
            || stderr.contains("permission denied"));
    if env_lacks_namespace {
        println!(
            "{SKIP_MARKER}: the mount-boundary case cannot run in this environment (namespace capability unavailable): {stderr}"
        );
        return;
    }
    panic!("the mount-namespace child failed:\n{stdout}\n{stderr}");
}

/// The body of the mount-boundary case, executed inside the namespace.
#[cfg(target_os = "linux")]
fn run_mount_boundary_case() {
    let root = TempRoot::new("mount-boundary");
    let store = FileStore::new(root.path());
    let mut pkg = package("mount");
    store.save_package(&pkg).expect("save package");

    let project_dir = store.project_dir(&project_id("mount"));
    let outside = root.path().join("outside-mount");
    std::fs::create_dir_all(&outside).expect("create the outside directory");

    // The outside directory must live on **another filesystem**, otherwise the
    // device boundary cannot be observed. A tmpfs mounted inside the
    // namespace provides one without touching the host.
    let mounted = std::process::Command::new("mount")
        .args(["-t", "tmpfs", "-o", "size=1m", "tmpfs"])
        .arg(&outside)
        .output();
    match mounted {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            println!(
                "{SKIP_MARKER}: cannot mount a tmpfs for the mount-boundary case: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        Err(error) => {
            println!("{SKIP_MARKER}: cannot run `mount` for the mount-boundary case: {error}");
            return;
        }
    }
    std::fs::write(outside.join("secret.txt"), SECRET).expect("seed the secret");

    // Bind-mount the outside directory inside the project package: the path
    // is lexically inside the package, the bytes are not.
    let mount_point = project_dir.join("mnt");
    std::fs::create_dir_all(&mount_point).expect("create the mount point");
    let bind = std::process::Command::new("mount")
        .args(["--bind"])
        .arg(&outside)
        .arg(&mount_point)
        .output();
    match bind {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            println!(
                "{SKIP_MARKER}: cannot bind-mount for the mount-boundary case: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        Err(error) => {
            println!("{SKIP_MARKER}: cannot run `mount --bind`: {error}");
            return;
        }
    }

    // Positive control: the mount is really in place and exposes the outside
    // directory. Without this the negative assertions below could pass
    // vacuously.
    assert_eq!(
        std::fs::read_to_string(mount_point.join("secret.txt")).expect("the mount point resolves"),
        SECRET,
        "the mount point must really expose the outside directory"
    );

    // A write through the mount point must be refused, and the outside
    // directory must not gain a file.
    let error = store
        .write_artifact(
            &mut pkg,
            id("artifact:mount"),
            "canonical_ir",
            "mnt/escaped.txt",
            "PAYLOAD",
            Vec::new(),
        )
        .expect_err("a write through a mount point must be refused");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "a write through a mount point must be a confinement rejection, actual: {error}"
    );
    assert!(
        !outside.join("escaped.txt").exists(),
        "a refused write must not create a file outside the project root"
    );

    // A read through the mount point must be refused as well.
    let error = store
        .read_artifact(&project_id("mount"), "mnt/secret.txt")
        .expect_err("a read through a mount point must be refused");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "a read through a mount point must be a confinement rejection, actual: {error}"
    );

    // A delete through the mount point must be refused: the outside file must
    // survive.
    let error = store
        .remove_artifact(&project_id("mount"), "mnt/secret.txt")
        .expect_err("a delete through a mount point must be refused");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "a delete through a mount point must be a confinement rejection, actual: {error}"
    );
    assert!(
        outside.join("secret.txt").exists(),
        "the outside file must survive a delete through a mount point"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("secret.txt")).expect("read the secret"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );

    println!("{MOUNT_CHILD_MARKER}");
}

// ---------------------------------------------------------------------------
// Delete through a symlinked directory
// ---------------------------------------------------------------------------

/// The Unix counterpart of the Windows junction delete case: deleting through
/// a symlinked directory must never delete the outside file.
#[cfg(unix)]
#[test]
fn negative_delete_through_a_symlinked_directory_spares_the_outside_file() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("delete-symlinked-dir");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("delete"))
        .expect("save package");

    let outside = root.path().join("outside-delete");
    std::fs::create_dir_all(&outside).expect("create the outside directory");
    std::fs::write(outside.join("secret.txt"), SECRET).expect("seed the secret");

    let project_dir = store.project_dir(&project_id("delete"));
    symlink(&outside, project_dir.join("link")).expect("create the symlinked directory");

    // The delete may be refused, or it may remove the link itself — but it
    // must never remove the file the link points at.
    if let Err(error) = store.remove_artifact(&project_id("delete"), "link/secret.txt") {
        let text = error.to_string();
        assert!(
            text.contains("ABE-STOR-002") || text.contains("ABE-STOR-003"),
            "a refused delete must be a confinement rejection, actual: {error}"
        );
    }

    assert!(
        outside.join("secret.txt").exists(),
        "deleting through a symlinked directory must never delete the outside file"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("secret.txt")).expect("read the secret"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
}

// ---------------------------------------------------------------------------
// Windows symlink-replacement race
// ---------------------------------------------------------------------------

/// The Windows counterpart of the Unix symlink-replacement race: a symlink
/// swapped in under the target must never be written through.
#[cfg(windows)]
#[test]
fn negative_windows_symlink_replacement_race_cannot_escape_the_root() {
    use std::os::windows::fs::symlink_file;
    use std::sync::atomic::{AtomicBool, Ordering};

    let root = TempRoot::new("windows-symlink-race");
    let store = FileStore::new(root.path());
    let mut pkg = package("race");
    store.save_package(&pkg).expect("save package");

    let outside = root.path().join("outside-race.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret");

    let project_dir = store.project_dir(&project_id("race"));
    let target = project_dir.join("target.txt");

    // A file symlink needs developer mode or administrator rights. When it
    // cannot be created the case is skipped with an explicit marker instead
    // of passing without exercising anything.
    if symlink_file(&outside, &target).is_err() {
        println!(
            "{SKIP_MARKER}: the Windows symlink race needs a file symlink \
             (developer mode or administrator rights)"
        );
        return;
    }

    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let racer = {
        let stop = stop.clone();
        let target = target.clone();
        let outside = outside.clone();
        std::thread::spawn(move || {
            let mut iteration = 0u64;
            while !stop.load(Ordering::Relaxed) {
                iteration += 1;
                let _ = std::fs::remove_file(&target);
                if iteration % 2 == 0 {
                    let _ = std::fs::write(&target, b"legitimate");
                } else {
                    let _ = symlink_file(&outside, &target);
                }
            }
        })
    };

    let mut escaped = false;
    for index in 0..200 {
        let outcome = store.write_artifact(
            &mut pkg,
            id(&format!("artifact:race-{index}")),
            "canonical_ir",
            "target.txt",
            "PAYLOAD",
            Vec::new(),
        );
        if outcome.is_ok() {
            // A successful write must have produced a regular file inside the
            // project root, never a write through the symlink.
            if std::fs::read_to_string(&outside).unwrap_or_default() == "PAYLOAD" {
                escaped = true;
                break;
            }
        }
    }
    stop.store(true, Ordering::Relaxed);
    racer.join().expect("the racer thread must finish");

    assert!(
        !escaped,
        "a symlink-replacement race must never write through to the outside target"
    );
    assert_ne!(
        std::fs::read_to_string(&outside).expect("read the outside file"),
        "PAYLOAD",
        "the bytes outside the project root must be untouched"
    );
}

// ---------------------------------------------------------------------------
// The recorded open mode of a SQLite database
// ---------------------------------------------------------------------------

/// The way a SQLite database was opened is recorded, so that the platform
/// limitation is visible instead of hidden.
#[test]
fn the_sqlite_open_mode_is_recorded() {
    let root = TempRoot::new("sqlite-open-mode");
    let path = root.path().join("index.db");

    let index = SqliteIndex::open(&path).expect("open the index");
    assert!(
        path.is_file(),
        "the database must be created in the directory that holds it"
    );

    if cfg!(target_os = "linux") {
        assert_eq!(
            index.open_mode(),
            SqliteOpenMode::HandleDerived,
            "Linux derives the database path from the directory handle"
        );
    } else {
        assert_eq!(
            index.open_mode(),
            SqliteOpenMode::AmbientPath,
            "platforms without a handle-derived path open the database ambiently"
        );
        assert_eq!(
            KNOWN_LIMITATION_AMBIENT_SQLITE_OPEN, "ABE-STOR-005",
            "the ambient open must stay a named, recorded limitation"
        );
    }
}

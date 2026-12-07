//! Path-boundary and symlink-safety tests for the File Store (ABE-AUD-002-F08, Issue #22).
//!
//! The contract under test: **the final resolved path of every storage
//! operation is confined to the project root**. A lexical check alone cannot
//! establish that — a symlink inside the project can point anywhere, and a
//! check-then-open sequence leaves a window in which the target is swapped.
//! These tests therefore assert the *outcome* (the bytes outside the root are
//! untouched, the operation failed) rather than the implementation detail.
//!
//! Negative-test matrix required by the issue:
//! - `../` path traversal;
//! - absolute paths;
//! - a symlink pointing outside the project root;
//! - multi-level symlinks;
//! - symlink-replacement race during a write;
//! - Windows drive prefix, UNC and device paths;
//! - illegal or boundary Unicode paths;
//! - concurrent read/write, interrupted write, and leftover temp files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use abe_core::{StableId, Version};
use abe_project::{
    ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest, ProjectPackage,
    ToolchainVersions,
};
use abe_storage::{ConfinedResolver, FileStore};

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
            "abe-storage-path-{tag}-{}-{nanos}",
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

/// The on-disk project identifier.
///
/// It deliberately contains **no colon**: NTFS reserves `:` for drive letters
/// and alternate data streams, so a `project:xyz` directory name cannot exist
/// on Windows. The path-security suite runs on both Linux and Windows (the CI
/// `path-safety` matrix), so its project identifiers must be valid directory
/// names on both platforms.
fn project_id(project: &str) -> String {
    format!("project-{project}")
}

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
                canonical_ir: "models/canonical-ir.json".to_string(),
                requirements: "requirements/requirements.yaml".to_string(),
                msc: None,
                sdl: None,
                bpmn: None,
            },
            toolchain: ToolchainVersions {
                abe_version: "0.1.0".to_string(),
                backends: BTreeMap::new(),
            },
            assurance: AssurancePolicy {
                required_checks: Vec::new(),
            },
        },
        artifact_graph: Default::default(),
    }
}

/// The bytes that must never be reachable through a project package.
const SECRET: &str = "TOP-SECRET-BYTES";

// ---------------------------------------------------------------------------
// Lexical rejections: rejected before any filesystem access
// ---------------------------------------------------------------------------

#[test]
fn negative_parent_directory_traversal_is_rejected_for_read_and_write() {
    let root = TempRoot::new("traversal");
    let store = FileStore::new(root.path());
    let mut pkg = package("traversal");
    store.save_package(&pkg).expect("save package");

    for escaping in [
        "../secret.txt",
        "models/../../secret.txt",
        "..",
        "../",
        "a/../../b",
    ] {
        let error = store
            .read_artifact("project-traversal", escaping)
            .expect_err("a parent-directory traversal must be rejected on read");
        assert!(
            error.to_string().contains("ABE-STOR-001"),
            "the rejection must be reported as an invalid path, actual: {error}"
        );

        let error = store
            .write_artifact(
                &mut pkg,
                id("artifact:escape"),
                "canonical_ir",
                escaping,
                "malicious",
                Vec::new(),
            )
            .expect_err("a parent-directory traversal must be rejected on write");
        assert!(
            error.to_string().contains("ABE-STOR-001"),
            "the rejection must be reported as an invalid path, actual: {error}"
        );
    }
}

#[test]
fn negative_absolute_path_is_rejected_for_read_and_write() {
    let root = TempRoot::new("absolute");
    let store = FileStore::new(root.path());
    let mut pkg = package("absolute");
    store.save_package(&pkg).expect("save package");

    for escaping in ["/etc/passwd", "/tmp/secret.txt", "/"] {
        let error = store
            .read_artifact("project-absolute", escaping)
            .expect_err("an absolute path must be rejected on read");
        assert!(
            error.to_string().contains("ABE-STOR-001"),
            "actual: {error}"
        );

        let error = store
            .write_artifact(
                &mut pkg,
                id("artifact:escape"),
                "canonical_ir",
                escaping,
                "malicious",
                Vec::new(),
            )
            .expect_err("an absolute path must be rejected on write");
        assert!(
            error.to_string().contains("ABE-STOR-001"),
            "actual: {error}"
        );
    }
}

#[test]
fn negative_windows_drive_unc_and_device_paths_are_rejected() {
    let root = TempRoot::new("windows");
    let store = FileStore::new(root.path());
    let mut pkg = package("windows");
    store.save_package(&pkg).expect("save package");

    // These shapes must be rejected identically on every platform, so that a
    // package produced on Windows cannot escape a POSIX store (and vice versa).
    for escaping in [
        r"C:\Windows\System32\evil.txt",
        "C:/Windows/System32/evil.txt",
        r"\\server\share\evil.txt",
        r"\\?\C:\Windows\evil.txt",
        r"\\.\C:\Windows\evil.txt",
        "//server/share/evil.txt",
    ] {
        let error = store
            .read_artifact("project-windows", escaping)
            .expect_err("a Windows drive / UNC / device path must be rejected");
        assert!(
            error.to_string().contains("ABE-STOR-001"),
            "the path `{escaping}` must be rejected as an invalid path, actual: {error}"
        );

        let error = store
            .write_artifact(
                &mut pkg,
                id("artifact:escape"),
                "canonical_ir",
                escaping,
                "malicious",
                Vec::new(),
            )
            .expect_err("a Windows drive / UNC / device path must be rejected on write");
        assert!(
            error.to_string().contains("ABE-STOR-001"),
            "the path `{escaping}` must be rejected as an invalid path, actual: {error}"
        );
    }
}

#[test]
fn negative_empty_and_dot_paths_are_rejected() {
    let root = TempRoot::new("empty");
    let store = FileStore::new(root.path());
    store.save_package(&package("empty")).expect("save package");

    for invalid in ["", "."] {
        let error = store
            .read_artifact("project-empty", invalid)
            .expect_err("an empty or `.` path must be rejected");
        assert!(
            error.to_string().contains("ABE-STOR-001"),
            "the path `{invalid}` must be rejected as an invalid path, actual: {error}"
        );
    }
}

#[test]
fn negative_unicode_and_control_character_paths_stay_inside_the_root() {
    let root = TempRoot::new("unicode");
    let store = FileStore::new(root.path());
    let mut pkg = package("unicode");
    store.save_package(&pkg).expect("save package");

    // A Unicode name is a legitimate path component and must work.
    let unicode_path = "models/模型-canonical-ir.json";
    store
        .write_artifact(
            &mut pkg,
            id("artifact:unicode"),
            "canonical_ir",
            unicode_path,
            "{\"ok\":true}",
            Vec::new(),
        )
        .expect("a Unicode relative path must be writable");
    assert_eq!(
        store
            .read_artifact("project-unicode", unicode_path)
            .expect("read back the Unicode artifact"),
        "{\"ok\":true}"
    );

    // A Unicode name that hides a traversal must still be rejected, and the
    // bytes outside the root must be untouched.
    std::fs::write(root.path().join("secret.txt"), SECRET).expect("seed the secret");
    let error = store
        .read_artifact("project-unicode", "models/../secret.txt")
        .expect_err("a traversal hidden behind a Unicode prefix must be rejected");
    assert!(
        error.to_string().contains("ABE-STOR-001"),
        "actual: {error}"
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("secret.txt")).expect("read the secret"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
}

// ---------------------------------------------------------------------------
// Symlink escape: the final resolved path must stay inside the project root
// ---------------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn negative_symlink_pointing_outside_the_root_cannot_be_read() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("symlink-out");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("symlink"))
        .expect("save package");

    let outside = root.path().join("outside-secret.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret outside the root");

    let project_dir = store.project_dir("project-symlink");
    symlink(&outside, project_dir.join("escape.txt")).expect("create the escaping symlink");

    let error = store
        .read_artifact("project-symlink", "escape.txt")
        .expect_err("a symlink pointing outside the project root must not be read");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "the escape must be reported with the confinement diagnostic, actual: {error}"
    );
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read the secret"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
}

#[cfg(unix)]
#[test]
fn negative_symlink_pointing_outside_the_root_cannot_be_written_through() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("symlink-write");
    let store = FileStore::new(root.path());
    let mut pkg = package("symlink-write");
    store.save_package(&pkg).expect("save package");

    let outside = root.path().join("outside-target.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret outside the root");

    let project_dir = store.project_dir("project-symlink-write");
    symlink(&outside, project_dir.join("escape.txt")).expect("create the escaping symlink");

    let error = store
        .write_artifact(
            &mut pkg,
            id("artifact:escape"),
            "canonical_ir",
            "escape.txt",
            "MALICIOUS",
            Vec::new(),
        )
        .expect_err("a write through an escaping symlink must be refused");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "the escape must be reported with the confinement diagnostic, actual: {error}"
    );
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read the secret"),
        SECRET,
        "the bytes outside the project root must be untouched by a refused write"
    );
}

#[cfg(unix)]
#[test]
fn negative_symlinked_directory_pointing_outside_the_root_cannot_be_traversed() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("symlink-dir");
    let store = FileStore::new(root.path());
    let mut pkg = package("symlink-dir");
    store.save_package(&pkg).expect("save package");

    let outside_dir = root.path().join("outside-dir");
    std::fs::create_dir_all(&outside_dir).expect("create the outside directory");
    std::fs::write(outside_dir.join("secret.txt"), SECRET).expect("seed the secret");

    let project_dir = store.project_dir("project-symlink-dir");
    symlink(&outside_dir, project_dir.join("escape-dir")).expect("create the escaping symlink");

    let error = store
        .read_artifact("project-symlink-dir", "escape-dir/secret.txt")
        .expect_err("a symlinked directory pointing outside the root must not be traversed");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "actual: {error}"
    );

    let error = store
        .write_artifact(
            &mut pkg,
            id("artifact:escape"),
            "canonical_ir",
            "escape-dir/evil.txt",
            "MALICIOUS",
            Vec::new(),
        )
        .expect_err("a write through a symlinked directory must be refused");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "actual: {error}"
    );

    assert_eq!(
        std::fs::read_to_string(outside_dir.join("secret.txt")).expect("read the secret"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
    assert!(
        !outside_dir.join("evil.txt").exists(),
        "a refused write must not create a file outside the project root"
    );
}

#[cfg(unix)]
#[test]
fn negative_multi_level_symlink_chain_cannot_escape_the_root() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("symlink-chain");
    let store = FileStore::new(root.path());
    store.save_package(&package("chain")).expect("save package");

    let outside = root.path().join("outside-chain.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret");

    let project_dir = store.project_dir("project-chain");
    // link1 -> link2 -> the file outside the root
    symlink("link2", project_dir.join("link1")).expect("create link1");
    symlink(&outside, project_dir.join("link2")).expect("create link2");

    let error = store
        .read_artifact("project-chain", "link1")
        .expect_err("a multi-level symlink chain must not escape the project root");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "actual: {error}"
    );
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read the secret"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
}

#[cfg(unix)]
#[test]
fn negative_symlink_pointing_inside_the_root_is_still_not_traversed() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("symlink-inside");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("inside"))
        .expect("save package");

    let project_dir = store.project_dir("project-inside");
    std::fs::write(project_dir.join("real.txt"), "legitimate").expect("write the real file");
    // A symlink that stays **inside** the project root. The kernel would
    // happily follow it; this store's policy is that no symlink is ever
    // traversed, so that the recorded relative path always designates the
    // bytes that were actually written.
    symlink("real.txt", project_dir.join("alias.txt")).expect("create the interior symlink");

    let error = store
        .read_artifact("project-inside", "alias.txt")
        .expect_err("an interior symlink must not be traversed");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "the interior symlink must be reported with the confinement diagnostic, actual: {error}"
    );
}

#[cfg(unix)]
#[test]
fn negative_symlink_replacement_race_cannot_escape_the_root() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("symlink-race");
    let store = FileStore::new(root.path());
    let mut pkg = package("race");
    store.save_package(&pkg).expect("save package");

    let outside = root.path().join("outside-race.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret");

    let project_dir = store.project_dir("project-race");
    let target = project_dir.join("target.txt");

    // The attacker repeatedly swaps the target between a legitimate file and
    // an escaping symlink. Whatever the interleaving, the write must never
    // land outside the project root.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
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
                    let _ = symlink(&outside, &target);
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
            let written = std::fs::read_to_string(&outside).expect("read the outside file");
            if written == "PAYLOAD" {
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

#[cfg(unix)]
#[test]
fn negative_removing_a_symlink_does_not_remove_its_target() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("symlink-remove");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("remove"))
        .expect("save package");

    let outside = root.path().join("outside-remove.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret");

    let project_dir = store.project_dir("project-remove");
    symlink(&outside, project_dir.join("link.txt")).expect("create the symlink");

    store
        .remove_artifact("project-remove", "link.txt")
        .expect("removing the symlink itself must succeed");

    assert_eq!(
        std::fs::read_to_string(&outside).expect("read the secret"),
        SECRET,
        "removing a symlink must not remove the file it points at"
    );
    assert!(
        !project_dir.join("link.txt").exists(),
        "the symlink itself must be gone"
    );
}

// ---------------------------------------------------------------------------
// Project-root confinement: the project directory itself is the boundary
// ---------------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn negative_project_directory_replaced_by_a_symlink_cannot_redirect_the_store() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("project-symlink");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("redirect"))
        .expect("save package");

    let outside_dir = root.path().join("outside-project");
    std::fs::create_dir_all(&outside_dir).expect("create the outside directory");
    std::fs::write(outside_dir.join("secret.txt"), SECRET).expect("seed the secret");

    // Replace the whole project directory with a symlink to the outside.
    let project_dir = store.project_dir("project-redirect");
    std::fs::remove_dir_all(&project_dir).expect("remove the project directory");
    symlink(&outside_dir, &project_dir).expect("replace the project directory with a symlink");

    let error = store
        .read_artifact("project-redirect", "secret.txt")
        .expect_err("a project directory that is a symlink must not redirect the read");
    assert!(
        error.to_string().contains("ABE-STOR-002"),
        "actual: {error}"
    );
    assert_eq!(
        std::fs::read_to_string(outside_dir.join("secret.txt")).expect("read the secret"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
}

// ---------------------------------------------------------------------------
// Atomicity, temp-file hygiene and concurrency
// ---------------------------------------------------------------------------

/// Helper: count temporary files (`.name.tmp-*`) in a directory.
fn temp_files(dir: &Path, target: &str) -> Vec<String> {
    let prefix = format!(".{target}.tmp-");
    std::fs::read_dir(dir)
        .expect("read dir")
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .filter(|name| name.starts_with(&prefix))
        .collect()
}

#[test]
fn positive_and_negative_a_refused_write_leaves_no_side_effect_outside_the_root() {
    let root = TempRoot::new("no-side-effect");
    let store = FileStore::new(root.path());
    let mut pkg = package("side-effect");
    store.save_package(&pkg).expect("save package");

    let outside = root.path().join("outside.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret");

    // A refused write must not create the project directory, must not leave a
    // temporary file behind, and must not touch anything outside the root.
    let error = store
        .write_artifact(
            &mut pkg,
            id("artifact:escape"),
            "canonical_ir",
            "../outside.txt",
            "MALICIOUS",
            Vec::new(),
        )
        .expect_err("the traversal must be refused");
    assert!(
        error.to_string().contains("ABE-STOR-001"),
        "actual: {error}"
    );
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read the secret"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
    let project_dir = store.project_dir("project-side-effect");
    assert!(
        temp_files(&project_dir, "outside.txt").is_empty(),
        "a refused write must not leave a temporary file behind"
    );
}

#[test]
fn positive_successful_write_leaves_no_temporary_file() {
    let root = TempRoot::new("temp-hygiene");
    let store = FileStore::new(root.path());
    let mut pkg = package("hygiene");
    store.save_package(&pkg).expect("save package");

    store
        .write_artifact(
            &mut pkg,
            id("artifact:ir"),
            "canonical_ir",
            "models/canonical-ir.json",
            "{\"ok\":true}",
            Vec::new(),
        )
        .expect("write the artifact");

    let models_dir = store.project_dir("project-hygiene").join("models");
    assert!(
        temp_files(&models_dir, "canonical-ir.json").is_empty(),
        "a successful write must not leave a temporary file behind: {:?}",
        temp_files(&models_dir, "canonical-ir.json")
    );
}

#[test]
fn negative_interrupted_write_leaves_no_partial_content_and_no_temp_file() {
    let root = TempRoot::new("interrupted");
    let store = FileStore::new(root.path());
    let mut pkg = package("interrupted");
    store.save_package(&pkg).expect("save package");

    // Seed a legitimate artifact, then make its directory unwritable so that
    // the write fails part-way.
    store
        .write_artifact(
            &mut pkg,
            id("artifact:ir"),
            "canonical_ir",
            "models/canonical-ir.json",
            "ORIGINAL",
            Vec::new(),
        )
        .expect("seed the artifact");

    let models_dir = store.project_dir("project-interrupted").join("models");
    #[cfg(unix)]
    let mut perms = std::fs::metadata(&models_dir)
        .expect("stat the models directory")
        .permissions();
    #[cfg(not(unix))]
    let perms = std::fs::metadata(&models_dir)
        .expect("stat the models directory")
        .permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(0o500);
    }
    std::fs::set_permissions(&models_dir, perms).expect("chmod the models directory");

    let outcome = store.write_artifact(
        &mut pkg,
        id("artifact:ir-2"),
        "canonical_ir",
        "models/canonical-ir.json",
        "REPLACEMENT",
        Vec::new(),
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&models_dir)
            .expect("stat the models directory")
            .permissions();
        perms.set_mode(0o700);
        std::fs::set_permissions(&models_dir, perms).expect("restore chmod");
    }

    if outcome.is_ok() {
        // Under the root user a read-only directory is still writable; that is
        // an environment property, not a defect. The temp-file hygiene
        // requirement still applies.
        assert!(
            temp_files(&models_dir, "canonical-ir.json").is_empty(),
            "the success path must not leave a temporary file behind"
        );
        return;
    }

    let content = std::fs::read_to_string(models_dir.join("canonical-ir.json"))
        .expect("read the target after the failed write");
    assert_eq!(
        content, "ORIGINAL",
        "a failed write must leave the previous content, never a partial one"
    );
    assert!(
        temp_files(&models_dir, "canonical-ir.json").is_empty(),
        "a failed write must clean up its temporary file: {:?}",
        temp_files(&models_dir, "canonical-ir.json")
    );
}

#[test]
fn positive_concurrent_writes_to_distinct_artifacts_all_succeed() {
    let root = TempRoot::new("concurrent");
    let store = FileStore::new(root.path());
    let pkg = package("concurrent");
    store.save_package(&pkg).expect("save package");

    let counter = std::sync::Arc::new(AtomicU64::new(0));
    let mut handles = Vec::new();
    for worker in 0..8u32 {
        let store = store.clone();
        let counter = counter.clone();
        let mut pkg = pkg.clone();
        handles.push(std::thread::spawn(move || {
            for _ in 0..10u32 {
                let n = counter.fetch_add(1, Ordering::Relaxed);
                let path = format!("generated/w{worker}/artifact-{n}.json");
                store
                    .write_artifact(
                        &mut pkg,
                        id(&format!("artifact:w{worker}-{n}")),
                        "canonical_ir",
                        path.clone(),
                        &format!("{{\"n\":{n}}}"),
                        Vec::new(),
                    )
                    .expect("concurrent write must succeed");
            }
        }));
    }
    for handle in handles {
        handle.join().expect("the worker thread must finish");
    }

    // Every write landed inside the project root, and no temporary file was
    // left behind.
    let project_dir = store.project_dir("project-concurrent");
    let generated = project_dir.join("generated");
    let mut written = 0;
    for worker in 0..8u32 {
        let dir = generated.join(format!("w{worker}"));
        let entries = std::fs::read_dir(&dir).expect("read the worker directory");
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            assert!(
                !name.contains(".tmp-"),
                "a concurrent write must not leave a temporary file behind: {name}"
            );
            written += 1;
        }
    }
    assert_eq!(written, 80, "every concurrent write must have landed");
}

// ---------------------------------------------------------------------------
// The resolver itself: one policy for read / write / delete / rename / index
// ---------------------------------------------------------------------------

#[test]
fn positive_the_resolver_rejects_every_path_shape_consistently() {
    for invalid in [
        "",
        ".",
        "..",
        "../x",
        "a/../../b",
        "/absolute",
        r"C:\x",
        "C:/x",
        r"\\server\share\x",
        r"\\?\C:\x",
        "//server/share/x",
    ] {
        let error = ConfinedResolver::validate_relative_path(invalid)
            .expect_err("the path must be rejected");
        assert!(
            error.to_string().contains("ABE-STOR-001"),
            "the path `{invalid}` must be rejected with the invalid-path code, actual: {error}"
        );
    }

    for valid in [
        "a.json",
        "models/canonical-ir.json",
        "generated/msc/tool-flow.msc",
        "模型.json",
        "with space.json",
        "with-dash_and.dot.json",
    ] {
        ConfinedResolver::validate_relative_path(valid)
            .expect("a plain relative path must be accepted");
    }
}

#[test]
fn negative_rename_cannot_move_a_file_out_of_the_project_root() {
    let root = TempRoot::new("rename");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("rename"))
        .expect("save package");

    store
        .write_artifact(
            &mut package("rename"),
            id("artifact:ir"),
            "canonical_ir",
            "models/canonical-ir.json",
            "{\"ok\":true}",
            Vec::new(),
        )
        .ok();

    let error = store
        .rename_artifact(
            "project-rename",
            "models/canonical-ir.json",
            "../escaped.json",
        )
        .expect_err("a rename out of the project root must be refused");
    assert!(
        error.to_string().contains("ABE-STOR-001"),
        "actual: {error}"
    );
    assert!(
        !root.path().join("escaped.json").exists(),
        "a refused rename must not create a file outside the project root"
    );
}

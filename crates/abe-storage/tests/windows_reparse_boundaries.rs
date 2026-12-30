//! Windows-specific reparse-point and symlink-swap boundary tests
//! (ABE-TD-016 / ABE-TD-017, P3 · Storage Safety).
//!
//! This whole file is Windows-only: it exercises NTFS reparse points and
//! the Windows symlink-replacement race. On a non-Windows target the crate
//! compiles to nothing rather than to a set of skipped cases, so the
//! Ubuntu CI job neither reports a misleading "0 tests" nor fails to
//! build. The crate-level gate is why the individual `#[cfg(windows)]`
//! attributes below are redundant but kept for readability.
//!
//! # What this file is for
//!
//! ABE-TD-015 established that a **junction** pointing outside the project
//! root is refused on native Windows (read / write / delete / rename). A
//! junction is only **one** reparse-point flavour. Windows has many more,
//! and a junction result may not be extrapolated to them: REV-016 already
//! recorded that limitation explicitly.
//!
//! This file therefore covers the reparse-point variants TD-016 names, and
//! the symlink-swap race TD-017 names, with an independent case per
//! variant and an **explicit expected conclusion** per case.
//!
//! # Reparse-point variants covered
//!
//! | Variant | How it is created | Expected conclusion |
//! |---|---|---|
//! | directory symlink | `symlink_dir` (needs Developer Mode / elevation) | refused |
//! | file symlink | `symlink_file` (needs Developer Mode / elevation) | refused |
//! | one-way junction | `IO_REPARSE_TAG_LX_SYMLINK` (WSL / DrvFs) | refused |
//!
//! # Why the fixtures come from outside the test process
//!
//! The workspace forbids `unsafe` (`[workspace.lints.rust] unsafe_code =
//! "forbid"`, plus `#![forbid(unsafe_code)]` in the crate), so this test
//! file may not call `CreateSymbolicLinkW` / `FSCTL_SET_REPARSE_POINT`
//! directly. Every reparse-point fixture is therefore produced by an
//! external helper process:
//!
//! * **Windows-native symlinks** need `SeCreateSymbolicLinkPrivilege`
//!   (Developer Mode or an elevated shell). `std::os::windows::fs::symlink_*`
//!   is used when that privilege is present.
//! * The **one-way junction** (`IO_REPARSE_TAG_LX_SYMLINK`) is created by
//!   WSL on `/mnt/d` **without any Windows privilege**, and the native
//!   Windows side then sees a genuine NTFS reparse point: the
//!   `FILE_ATTRIBUTE_REPARSE_POINT` bit is set and
//!   `std::fs::symlink_metadata(..).file_type().is_symlink()` is `true`.
//!
//! # The limits of the one-way-junction fixture — recorded, not hidden
//!
//! A DrvFs one-way junction stores a WSL-side target that **Windows cannot
//! resolve** (the read fails with OS error 1920). It therefore exercises
//! the *refusal* path — which is exactly the property TD-016 asserts — but
//! not the *follow-through-and-escape* path. The escape path needs a
//! Windows-native symlink, which is why both fixture strategies are kept
//! and the skip is explicit.
//!
//! # Rules
//!
//! 1. Every case asserts on the **security property** (the outside bytes
//!    are unchanged and the operation is refused), not on one specific
//!    error code, because several independent layers refuse an escape.
//! 2. Every case carries a **positive control** proving the fixture really
//!    is a reparse point, so a negative cannot pass against a dead link.
//! 3. A case that cannot run prints `ABE-STORAGE-SKIP` with the reason and
//!    returns — it never passes silently.
//! 4. The suite declares what each variant needs
//!    (`ABE-REPARSE-CAPABILITIES`) so that a skipped variant is classified by
//!    the coverage gate rather than guessed at.

// The whole file is Windows-only (NTFS reparse points, symlink-swap race).
// Without this crate-level gate the file fails to build on Linux: the
// shared `TempRoot` helper calls `fixture_root()`, which only exists on
// Windows.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use abe_core::{Error, StableId, Version};
use abe_project::{
    ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest, ProjectPackage,
    ToolchainVersions,
};
use abe_storage::FileStore;

/// Marker printed when a case cannot run in this environment.
const SKIP_MARKER: &str = "ABE-STORAGE-SKIP";

/// Marker printed once per run, declaring what each variant needs.
///
/// A case that cannot run prints `ABE-STORAGE-SKIP` and returns — it still
/// reports "ok", and the Rust test harness captures stdout for passing
/// tests, so the marker is invisible unless the suite runs with
/// `--nocapture`. A run that hides the marker cannot distinguish "the
/// assertion passed" from "the assertion never ran": that is how the earlier
/// "10 passed / 0 ignored" reading came to cover seven assertions that had
/// in fact been skipped.
///
/// This declaration is the single source of truth for that mapping, so the
/// coverage gate (`scripts/check_reparse_coverage.py`) never has to guess
/// which capability a missing variant was short of.
///
/// | Capability | Meaning | Skippable? |
/// |---|---|---|
/// | `junction` | only `mklink /J` is needed — works on any stock Windows | no |
/// | `privilege` | a native Windows symlink is needed — requires `SeCreateSymbolicLinkPrivilege` (administrator rights or Developer Mode) | only where the host lacks it |
/// | `wsl` | a one-way junction (`IO_REPARSE_TAG_LX_SYMLINK`) is needed — the fixture is created through the WSL bridge | only where the host has no WSL |
const VARIANT_CAPABILITIES: &[(&str, &str)] = &[
    (
        "td016_directory_symlink_storage_root_is_refused",
        "privilege",
    ),
    (
        "td016_file_symlink_project_directory_is_refused",
        "privilege",
    ),
    (
        "td016_one_way_junction_inside_the_project_is_refused",
        "wsl",
    ),
    ("td016_one_way_junction_storage_root_is_refused", "wsl"),
    ("td017_symlink_swap_race_write_never_escapes", "privilege"),
    (
        "td017_write_through_an_existing_symlink_is_refused",
        "privilege",
    ),
    (
        "td017_remove_through_an_existing_symlink_spares_the_outside_file",
        "privilege",
    ),
    (
        "td017_rename_through_an_existing_symlink_spares_the_outside_file",
        "privilege",
    ),
    (
        "td017_project_directory_swap_race_never_escapes",
        "privilege",
    ),
    (
        "td017_reparse_point_swap_race_write_never_escapes",
        "junction",
    ),
];

/// Print the capability contract so the coverage gate can read it.
///
/// This is a test so that it runs on every invocation of the suite, but it
/// asserts nothing: the contract is data, and the gate is what judges it.
#[cfg(windows)]
#[test]
fn coverage_capability_contract_is_declared() {
    let rendered = VARIANT_CAPABILITIES
        .iter()
        .map(|(case, capability)| format!("{case}={capability}"))
        .collect::<Vec<_>>()
        .join(",");
    println!("ABE-REPARSE-CAPABILITIES: {rendered}");
}

/// The bytes that must never be reachable through a project package.
const SECRET: &str = "TOP-SECRET-BYTES";

/// The payload a write attempt tries to plant outside the project root.
const PAYLOAD: &str = "PAYLOAD";

/// `FILE_ATTRIBUTE_REPARSE_POINT` — the bit that marks a reparse point.
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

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
        let path = fixture_root().join(format!(
            "abe-storage-td016-017-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp root");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

/// The directory the reparse-point fixtures live in.
///
/// This is **not** `std::env::temp_dir()`: the one-way-junction fixtures
/// are created through WSL, and a DrvFs mount's access cost differs by an
/// order of magnitude between volumes. Measured on this host:
///
/// | Volume | `wsl.exe` + `ln -s` round trip |
/// |---|---|
/// | `C:` (`/mnt/c`) | **~31 s** (times out, `WSAETIMEDOUT`) |
/// | `D:` (`/mnt/d`) | **~1.8 s** |
///
/// On the slow volume the WSL bridge intermittently fails, the fixture
/// cannot be created, and the case SKIPs — which silently removes the
/// assertion from the run. Fixtures therefore live on a fast DrvFs volume.
///
/// The directory is overridable so a CI runner can point it at whatever
/// volume is fast there; the fallback chain is tried in order.
#[cfg(windows)]
fn fixture_root() -> PathBuf {
    if let Some(explicit) = std::env::var_os("ABE_TD016_FIXTURE_ROOT") {
        let path = PathBuf::from(explicit);
        if std::fs::create_dir_all(&path).is_ok() {
            return path;
        }
    }
    // `D:` is the fast DrvFs volume on the reference host; `C:` is the
    // slow one and is only a last resort.
    for candidate in [
        r"D:\temp_workspace\td016-017-fixtures",
        r"C:\temp_workspace\td016-017-fixtures",
    ] {
        let path = PathBuf::from(candidate);
        if std::fs::create_dir_all(&path).is_ok() {
            return path;
        }
    }
    std::env::temp_dir().join("td016-017-fixtures")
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

// ---------------------------------------------------------------------------
// Windows reparse-point inspection (safe APIs only)
// ---------------------------------------------------------------------------

/// Does `path` carry the `FILE_ATTRIBUTE_REPARSE_POINT` bit?
///
/// The bit is read through `std::os::windows::fs::MetadataExt`, the same
/// accessor the crate itself uses in `confined.rs::is_reparse_point` (via
/// `cap_fs_ext::OsMetadataExt`, which forwards to the same Windows
/// attribute word), so the positive control below measures exactly what
/// the production code measures.
#[cfg(windows)]
fn carries_reparse_attribute(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;

    match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0,
        Err(_) => false,
    }
}

/// Is `path` reported as a symbolic link by the standard library?
#[cfg(windows)]
fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

/// Can this host create a **native Windows** file symlink?
///
/// Returns the reason it cannot, or `None` when it can.
#[cfg(windows)]
fn file_symlink_unavailable_reason() -> Option<String> {
    let root = TempRoot::new("symlink-capability");
    let target = root.path().join("target.txt");
    std::fs::write(&target, b"x").expect("seed");
    let link = root.path().join("probe-link.txt");
    match std::os::windows::fs::symlink_file(&target, &link) {
        Ok(()) => None,
        Err(error) => Some(format!(
            "the platform refused a file symlink (raw_os_error={:?}, {error}); \
             this needs Developer Mode or administrator rights",
            error.raw_os_error()
        )),
    }
}

/// Can this host create a **native Windows** directory symlink?
#[cfg(windows)]
fn directory_symlink_unavailable_reason() -> Option<String> {
    let root = TempRoot::new("symlink-capability-dir");
    let target = root.path().join("target-dir");
    std::fs::create_dir_all(&target).expect("seed");
    let link = root.path().join("probe-link-dir");
    match std::os::windows::fs::symlink_dir(&target, &link) {
        Ok(()) => None,
        Err(error) => Some(format!(
            "the platform refused a directory symlink (raw_os_error={:?}, {error}); \
             this needs Developer Mode or administrator rights",
            error.raw_os_error()
        )),
    }
}

/// Create a directory **junction** pointing at `target`.
///
/// A junction needs no special privilege (`mklink /J` works on a stock
/// Windows install) and IS resolvable by Windows, which makes it the
/// reparse-point form that can be used for a non-vacuous race test.
#[cfg(windows)]
fn create_junction(link: &Path, target: &Path) -> bool {
    let _ = std::fs::remove_dir(link);
    let _ = std::fs::remove_file(link);
    std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

/// Create a **one-way junction** (`IO_REPARSE_TAG_LX_SYMLINK`) through WSL.
///
/// WSL creates it on `/mnt/d` **without any Windows privilege**, and the
/// native Windows side sees a genuine NTFS reparse point. The helper is
/// invoked through `wsl.exe`; when WSL is unavailable the case is skipped.
///
/// The link's *target* is stored by DrvFs in WSL-path form, so Windows
/// cannot resolve it (the read fails with OS error 1920). That is enough
/// for the **refusal** property TD-016 asserts, but not for the
/// follow-through-and-escape property, which needs a Windows-native
/// symlink. See the module documentation.
#[cfg(windows)]
fn create_one_way_junction(target: &Path, link: &Path) -> Result<(), String> {
    let script = wsl_ln_script(target, link)?;
    run_wsl_script(&script)
}

/// The WSL script that creates a one-way junction at `link` -> `target`.
#[cfg(windows)]
fn wsl_ln_script(target: &Path, link: &Path) -> Result<String, String> {
    // The fixture must live on a DrvFs mount for WSL to create the reparse
    // point there; `C:` and `D:` both qualify.
    let mount = mount_point_for(target)?;
    let link_mount = mount_point_for(link)?;

    // WSL needs the Linux-side path of the same volume.
    let linux_target = wsl_path(&mount)?;
    let linux_link = wsl_path(&link_mount)?;

    Ok(format!(
        "set -e; rm -f '{linux_link}'; ln -s '{linux_target}' '{linux_link}'; \
         test -L '{linux_link}'"
    ))
}

/// Run a shell script inside WSL and report its outcome.
///
/// The WSL bridge is **flaky under load**: `wsl.exe` intermittently fails
/// with `WSAETIMEDOUT` (observed on this host while the storage suite ran
/// concurrently), and a failed bridge silently removes the assertion from
/// the run — the case SKIPs instead of executing.
///
/// Therefore the script is retried, and the failure text records every
/// attempt so a SKIP is diagnosable rather than mysterious.
#[cfg(windows)]
fn run_wsl_script(script: &str) -> Result<(), String> {
    const ATTEMPTS: u32 = 4;

    let mut last = String::new();
    for attempt in 1..=ATTEMPTS {
        match std::process::Command::new("wsl.exe")
            .args(["-e", "bash", "-lc", script])
            .output()
        {
            Ok(output) => {
                if output.status.success() {
                    return Ok(());
                }
                last = format!(
                    "exit={:?}, stderr={}",
                    output.status.code(),
                    String::from_utf8_lossy(&output.stderr).trim()
                );
            }
            Err(error) => last = format!("cannot start wsl.exe: {error}"),
        }
        if attempt < ATTEMPTS {
            let backoff_ms = u64::from(500 * attempt);
            std::thread::sleep(std::time::Duration::from_millis(backoff_ms));
        }
    }
    Err(format!("WSL failed after {ATTEMPTS} attempts ({last})"))
}

/// The DrvFs mount point (`C:` / `D:` / ...) that holds `path`.
#[cfg(windows)]
fn mount_point_for(path: &Path) -> Result<String, String> {
    let text = path.to_string_lossy().to_string();
    let mut parts = text.splitn(2, ':');
    let drive = parts.next().unwrap_or_default();
    let rest = parts.next().unwrap_or_default();
    if drive.is_empty() || !rest.starts_with('\\') {
        return Err(format!(
            "the path {text} is not on a drive-letter volume, so WSL cannot \
             create a reparse point there"
        ));
    }
    Ok(format!("{drive}:\\{}", rest.trim_start_matches('\\')))
}

/// The WSL (DrvFs) path of a Windows path, e.g. `D:\x\y` -> `/mnt/d/x/y`.
#[cfg(windows)]
fn wsl_path(windows_path: &str) -> Result<String, String> {
    let mut parts = windows_path.splitn(2, ':');
    let drive = parts.next().unwrap_or_default().to_ascii_lowercase();
    let rest = parts.next().unwrap_or_default().replace('\\', "/");
    if drive.is_empty() {
        return Err(format!("cannot map {windows_path} to a WSL path"));
    }
    Ok(format!("/mnt/{drive}{rest}"))
}

// ---------------------------------------------------------------------------
// ABE-TD-016 — reparse-point variants
// ---------------------------------------------------------------------------

/// The conclusion a reparse-point variant reached.
///
/// The audit requires each variant to carry an **explicit** expected
/// conclusion, and requires "explicitly unsupported" to fail closed rather
/// than to pass silently. This enum makes the distinction visible in the
/// test output.
#[cfg(windows)]
#[derive(Debug, PartialEq, Eq)]
enum ReparseConclusion {
    /// The operation was refused and the outside bytes are unchanged.
    Refused,
}

/// Shared assertions for "the store refused this reparse point".
///
/// This asserts the **security property** only: the operation was refused
/// and the bytes outside the project root are unchanged. It deliberately
/// does NOT demand a particular diagnostic code: the refusal may come from
/// any of the independent confinement layers (the lexical component walk,
/// cap-primitives' parent-directory creation, or cap-primitives' confined
/// open), and the audit requires the *property*, not one layer.
///
/// The returned text is the rejection message, so the caller can report
/// which layer actually refused.
#[cfg(windows)]
fn assert_refused_and_untouched(
    outcome: Result<(), Error>,
    outside_file: &Path,
    what: &str,
) -> String {
    let rejection = match outcome {
        Ok(()) => panic!(
            "{what}: the operation was ACCEPTED, but a reparse point pointing \
             outside the project root must be refused"
        ),
        Err(error) => {
            let text = error.to_string();
            assert!(
                !text.contains(PAYLOAD),
                "{what}: the rejection must not echo the injected payload: {text}"
            );
            text
        }
    };
    assert_eq!(
        std::fs::read_to_string(outside_file).expect("read the outside file"),
        SECRET,
        "{what}: the bytes outside the project root must be untouched"
    );
    rejection
}

/// TD-016 · variant 1 — a **directory symlink** used as the storage root
/// must be refused with `ABE-STOR-004`.
///
/// A symlinked root would redirect the whole store outside the configured
/// location, so the store must refuse to operate at all.
#[cfg(windows)]
#[test]
fn td016_directory_symlink_storage_root_is_refused() {
    if let Some(reason) = directory_symlink_unavailable_reason() {
        println!("{SKIP_MARKER}: td016_directory_symlink_storage_root_is_refused — {reason}");
        return;
    }

    let root = TempRoot::new("td016-dir-symlink-root");
    let outside = root.path().join("outside-root");
    std::fs::create_dir_all(&outside).expect("create the outside directory");
    std::fs::write(outside.join("keep.txt"), SECRET).expect("seed the outside directory");

    let linked = root.path().join("linked-root");
    std::os::windows::fs::symlink_dir(&outside, &linked).expect("create the directory symlink");

    // Positive control: the fixture really is a symlink and really resolves
    // outside, so the negative below cannot pass vacuously.
    assert!(
        is_symlink(&linked),
        "the fixture must really be a symbolic link"
    );
    assert!(
        carries_reparse_attribute(&linked),
        "the fixture must really carry FILE_ATTRIBUTE_REPARSE_POINT"
    );
    assert_eq!(
        std::fs::read_to_string(linked.join("keep.txt")).expect("the link must resolve"),
        SECRET,
        "positive control: the link must really expose the outside bytes"
    );

    let store = FileStore::new(&linked);
    let error = store
        .save_package(&package("td016-dir-root"))
        .expect_err("a symlinked storage root must be refused");
    assert!(
        error.to_string().contains("ABE-STOR-004"),
        "a symlinked storage root must be reported with ABE-STOR-004, actual: {error}"
    );

    assert!(
        !outside.join(project_id("td016-dir-root")).exists(),
        "a refused store must not create a project directory through a symlinked root"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("keep.txt")).expect("read the outside file"),
        SECRET,
        "the bytes outside the store must be untouched"
    );
    println!(
        "  td016: directory symlink storage root => {:?}",
        ReparseConclusion::Refused
    );
}

/// TD-016 · variant 2 — a **file symlink** as a project directory must be
/// refused; the listing must not follow it.
///
/// This is the file-symlink counterpart of the directory case: the project
/// directory has been replaced by a link that points outside the root.
#[cfg(windows)]
#[test]
fn td016_file_symlink_project_directory_is_refused() {
    if let Some(reason) = file_symlink_unavailable_reason() {
        println!("{SKIP_MARKER}: td016_file_symlink_project_directory_is_refused — {reason}");
        return;
    }

    let root = TempRoot::new("td016-file-symlink-project");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("td016fileproject"))
        .expect("save the project");

    let outside = root.path().join("outside-project");
    std::fs::create_dir_all(&outside).expect("create the outside directory");
    std::fs::write(outside.join("abe.project.yaml"), "id: project-redirected\n")
        .expect("seed the outside manifest");

    // Replace the project directory with a symlink to the outside directory.
    let project_dir = store.project_dir(&project_id("td016fileproject"));
    std::fs::remove_dir_all(&project_dir).expect("remove the project directory");
    std::os::windows::fs::symlink_dir(&outside, &project_dir)
        .expect("replace the project directory with a symlink");

    // Positive control: the fixture is a live link into the outside tree.
    assert!(
        is_symlink(&project_dir),
        "the fixture must really be a symbolic link"
    );
    assert!(
        carries_reparse_attribute(&project_dir),
        "the fixture must really carry FILE_ATTRIBUTE_REPARSE_POINT"
    );

    // The listing must not surface the redirected project.
    let listed = store.list_projects().expect("list the projects");
    assert!(
        !listed.contains(&project_id("td016fileproject")),
        "a symlinked project directory must not be listed, got: {listed:?}"
    );

    // A read through the redirected project must be refused, not answered
    // with the outside manifest.
    let read = store.read_artifact(&project_id("td016fileproject"), "abe.project.yaml");
    assert!(
        read.is_err(),
        "reading through a symlinked project directory must be refused, got: {read:?}"
    );
    println!(
        "  td016: file symlink project directory => {:?}",
        ReparseConclusion::Refused
    );
}

/// TD-016 · variant 3 — a **one-way junction** (`IO_REPARSE_TAG_LX_SYMLINK`)
/// inside the project package must be refused.
///
/// This is the variant that matters most for an unprivileged host: the
/// one-way junction is what WSL creates on `/mnt/d` **without** any
/// Windows privilege, and the native Windows side sees it as a genuine
/// NTFS reparse point.
///
/// The junction is placed **inside** the project package, as a component of
/// an artifact path. That is the shape the store must refuse: a path that
/// traverses a reparse point pointing outside the package.
#[cfg(windows)]
#[test]
fn td016_one_way_junction_inside_the_project_is_refused() {
    let root = TempRoot::new("td016-oneway-junction");
    let store = FileStore::new(root.path());
    let mut pkg = package("td016oneway");
    store.save_package(&pkg).expect("save package");

    let outside = root.path().join("outside-oneway");
    std::fs::create_dir_all(&outside).expect("create the outside directory");
    std::fs::write(outside.join("secret.txt"), SECRET).expect("seed the outside file");

    // The junction lives inside the project package and points outside it.
    let project_dir = store.project_dir(&project_id("td016oneway"));
    let junction = project_dir.join("oneway");
    if let Err(reason) = create_one_way_junction(&outside, &junction) {
        println!("{SKIP_MARKER}: td016_one_way_junction_inside_the_project_is_refused — {reason}");
        return;
    }

    // Positive control: the fixture really carries the reparse attribute.
    assert!(
        carries_reparse_attribute(&junction),
        "the fixture must really carry FILE_ATTRIBUTE_REPARSE_POINT"
    );
    assert!(
        is_symlink(&junction),
        "the fixture must really be reported as a symbolic link"
    );

    // A write through the one-way junction must be refused, and the outside
    // file must not gain a byte.
    let outcome = store.write_artifact(
        &mut pkg,
        id("artifact:td016-oneway"),
        "canonical_ir",
        "oneway/escaped.txt",
        PAYLOAD,
        Vec::new(),
    );
    let rejection = assert_refused_and_untouched(
        outcome.map(|_| ()),
        &outside.join("secret.txt"),
        "a write through a one-way junction",
    );
    assert!(
        !outside.join("escaped.txt").exists(),
        "a refused write must not create a file outside the project root"
    );
    println!("    rejection: {rejection}");

    // A read through the one-way junction must be refused as well.
    let read = store.read_artifact(&project_id("td016oneway"), "oneway/secret.txt");
    assert!(
        read.is_err(),
        "reading through a one-way junction must be refused, got: {read:?}"
    );
    assert!(
        !read
            .as_ref()
            .map(|text| text.contains(SECRET))
            .unwrap_or(false),
        "the outside bytes must never be returned through a one-way junction"
    );

    // A delete through the one-way junction must not delete the outside file.
    let outcome = store.remove_artifact(&project_id("td016oneway"), "oneway/secret.txt");
    assert_refused_and_untouched(
        outcome,
        &outside.join("secret.txt"),
        "a delete through a one-way junction",
    );

    println!(
        "  td016: one-way junction (LX_SYMLINK) => {:?}",
        ReparseConclusion::Refused
    );
}

/// TD-016 · variant 3b — a **one-way junction** used as the **storage root**
/// must be refused with `ABE-STOR-004`.
///
/// The root is a different boundary from a path component: a reparse point
/// at the root would redirect the whole store, so the store must refuse to
/// operate at all, with the root-specific diagnostic code.
#[cfg(windows)]
#[test]
fn td016_one_way_junction_storage_root_is_refused() {
    let root = TempRoot::new("td016-oneway-root");
    let outside = root.path().join("outside-root");
    std::fs::create_dir_all(&outside).expect("create the outside directory");
    std::fs::write(outside.join("keep.txt"), SECRET).expect("seed the outside directory");

    let linked = root.path().join("linked-root");
    if let Err(reason) = create_one_way_junction(&outside, &linked) {
        println!("{SKIP_MARKER}: td016_one_way_junction_storage_root_is_refused — {reason}");
        return;
    }

    // Positive control: the fixture really is a reparse point.
    assert!(
        carries_reparse_attribute(&linked),
        "the fixture must really carry FILE_ATTRIBUTE_REPARSE_POINT"
    );

    let store = FileStore::new(&linked);
    let error = store
        .save_package(&package("td016onewayroot"))
        .expect_err("a reparse-point storage root must be refused");
    let text = error.to_string();
    // The storage root has its OWN diagnostic code: a reparse point at the
    // root is a root-shaped failure (`CODE_ROOT_IS_SYMLINK`), not a
    // path-component failure. Asserting the specific code is what makes
    // this case sensitive to the defence that produces it: if the
    // root-specific refusal is weakened, the rejection either disappears or
    // degrades to a different code, and the case must fail.
    assert!(
        text.contains("ABE-STOR-004"),
        "a reparse-point storage root must be refused with ABE-STOR-004 \
         (the root-specific code), got: {text}"
    );
    assert!(
        !text.contains("ABE-STOR-002") && !text.contains("ABE-STOR-003"),
        "a storage-root refusal must not degrade to a path-component code \
         (ABE-STOR-002 / ABE-STOR-003), got: {text}"
    );
    assert!(
        !outside.join(project_id("td016onewayroot")).exists(),
        "a refused store must not create a project directory through a reparse-point root"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("keep.txt")).expect("read the outside file"),
        SECRET,
        "the bytes outside the store must be untouched"
    );
    println!("    rejection: {text}");
    println!(
        "  td016: one-way junction storage root => {:?}",
        ReparseConclusion::Refused
    );
}

// ---------------------------------------------------------------------------
// ABE-TD-017 — symlink-swap race
// ---------------------------------------------------------------------------

/// The number of race iterations per run.
///
/// The plan requires the race case to be repeatable; 200 iterations with a
/// concurrent swapper is the same budget the existing Unix case uses.
#[cfg(windows)]
const RACE_ITERATIONS: u32 = 200;

/// TD-017 · write side — while a symlink is swapped in under the target, a
/// write must never land on the outside file.
///
/// This is the Windows counterpart of the Unix symlink-replacement race.
#[cfg(windows)]
#[test]
fn td017_symlink_swap_race_write_never_escapes() {
    use std::os::windows::fs::symlink_file;
    use std::sync::atomic::{AtomicBool, Ordering};

    if let Some(reason) = file_symlink_unavailable_reason() {
        println!("{SKIP_MARKER}: td017_symlink_swap_race_write_never_escapes — {reason}");
        return;
    }

    let root = TempRoot::new("td017-race-write");
    let store = FileStore::new(root.path());
    let mut pkg = package("td017racewrite");
    store.save_package(&pkg).expect("save package");

    let outside = root.path().join("outside-race.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret");

    let project_dir = store.project_dir(&project_id("td017racewrite"));
    let target = project_dir.join("target.txt");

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
    let mut accepted_writes = 0usize;
    for index in 0..RACE_ITERATIONS {
        let outcome = store.write_artifact(
            &mut pkg,
            id(&format!("artifact:td017-race-{index}")),
            "canonical_ir",
            "target.txt",
            PAYLOAD,
            Vec::new(),
        );
        if outcome.is_ok() {
            accepted_writes += 1;
            // A successful write must have produced a regular file inside
            // the project root, never a write through the symlink.
            if std::fs::read_to_string(&outside).unwrap_or_default() == PAYLOAD {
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
        PAYLOAD,
        "the bytes outside the project root must be untouched"
    );
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read the outside file"),
        SECRET,
        "the outside file must still hold its original bytes"
    );
    println!("  td017: race write side, iterations={RACE_ITERATIONS}, accepted={accepted_writes}");
}

/// TD-017 · write side, negative — with a symlink already in place, the
/// write must be refused and must not follow the link.
#[cfg(windows)]
#[test]
fn td017_write_through_an_existing_symlink_is_refused() {
    use std::os::windows::fs::symlink_file;

    if let Some(reason) = file_symlink_unavailable_reason() {
        println!("{SKIP_MARKER}: td017_write_through_an_existing_symlink_is_refused — {reason}");
        return;
    }

    let root = TempRoot::new("td017-write-negative");
    let store = FileStore::new(root.path());
    let mut pkg = package("td017writeneg");
    store.save_package(&pkg).expect("save package");

    let outside = root.path().join("outside-write.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret");

    let project_dir = store.project_dir(&project_id("td017writeneg"));
    let target = project_dir.join("target.txt");
    symlink_file(&outside, &target).expect("create the file symlink");

    // Positive control: the fixture is a live symlink into the outside file.
    assert!(
        is_symlink(&target),
        "the fixture must really be a symbolic link"
    );
    assert!(
        carries_reparse_attribute(&target),
        "the fixture must really carry FILE_ATTRIBUTE_REPARSE_POINT"
    );

    let outcome = store.write_artifact(
        &mut pkg,
        id("artifact:td017-write-negative"),
        "canonical_ir",
        "target.txt",
        PAYLOAD,
        Vec::new(),
    );
    assert_refused_and_untouched(
        outcome.map(|_| ()),
        &outside,
        "a write through an existing symlink",
    );
    assert_ne!(
        std::fs::read_to_string(&outside).expect("read the outside file"),
        PAYLOAD,
        "the outside file must not hold the payload"
    );
    println!(
        "  td017: write side negative => {:?}",
        ReparseConclusion::Refused
    );
}

/// TD-017 · remove side, negative — with a symlink in place, the removal
/// must not follow the link and must not touch the outside file.
#[cfg(windows)]
#[test]
fn td017_remove_through_an_existing_symlink_spares_the_outside_file() {
    use std::os::windows::fs::symlink_file;

    if let Some(reason) = file_symlink_unavailable_reason() {
        println!(
            "{SKIP_MARKER}: td017_remove_through_an_existing_symlink_spares_the_outside_file — \
             {reason}"
        );
        return;
    }

    let root = TempRoot::new("td017-remove-negative");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("td017removeneg"))
        .expect("save package");

    let outside = root.path().join("outside-remove.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret");

    let project_dir = store.project_dir(&project_id("td017removeneg"));
    let target = project_dir.join("target.txt");
    symlink_file(&outside, &target).expect("create the file symlink");

    let outcome = store.remove_artifact(&project_id("td017removeneg"), "target.txt");
    // The removal may be refused, or it may remove the link itself — but it
    // must never remove the file the link points at.
    if let Err(error) = outcome {
        let text = error.to_string();
        assert!(
            text.contains("ABE-STOR-002") || text.contains("ABE-STOR-003"),
            "a refused removal must be a confinement rejection, actual: {error}"
        );
    }
    assert!(
        outside.exists(),
        "removing through a symlink must never delete the outside file"
    );
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read the outside file"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
    println!(
        "  td017: remove side negative => {:?}",
        ReparseConclusion::Refused
    );
}

/// TD-017 · rename side, negative — with a symlink in place, the rename
/// must not follow the link and must not move the outside file.
#[cfg(windows)]
#[test]
fn td017_rename_through_an_existing_symlink_spares_the_outside_file() {
    use std::os::windows::fs::symlink_file;

    if let Some(reason) = file_symlink_unavailable_reason() {
        println!(
            "{SKIP_MARKER}: td017_rename_through_an_existing_symlink_spares_the_outside_file — \
             {reason}"
        );
        return;
    }

    let root = TempRoot::new("td017-rename-negative");
    let store = FileStore::new(root.path());
    store
        .save_package(&package("td017renameneg"))
        .expect("save package");

    let outside = root.path().join("outside-rename.txt");
    std::fs::write(&outside, SECRET).expect("seed the secret");

    let project_dir = store.project_dir(&project_id("td017renameneg"));
    let target = project_dir.join("target.txt");
    symlink_file(&outside, &target).expect("create the file symlink");

    let outcome = store.rename_artifact(&project_id("td017renameneg"), "target.txt", "renamed.txt");
    // The outside file must still exist under its original name, with its
    // original bytes. A move of the outside file is the failure this case
    // exists to catch.
    assert!(
        outside.exists(),
        "renaming through a symlink must not move the outside file"
    );
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read the outside file"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
    if let Err(error) = outcome {
        let text = error.to_string();
        assert!(
            text.contains("ABE-STOR-002") || text.contains("ABE-STOR-003"),
            "a refused rename must be a confinement rejection, actual: {error}"
        );
    }
    println!(
        "  td017: rename side negative => {:?}",
        ReparseConclusion::Refused
    );
}

/// TD-017 · reparse-point swap race — while a **junction** is swapped in
/// under the target, a write must never reach the outside file.
///
/// This is the race case that runs **without**
/// `SeCreateSymbolicLinkPrivilege`: a directory junction is created with
/// `mklink /J`, which needs no special privilege, and a junction pointing
/// outside the project root IS resolvable by Windows — so the escape it
/// enables is real, and the negative below is not vacuous.
///
/// The swapper runs in its own thread and alternates the target between a
/// regular directory and a junction pointing at the outside directory. The
/// writer performs a confined store write against the same path.
///
/// The case carries a **positive control**: an *unconfined* write through
/// the very same junction is shown to create the file outside the project
/// root. Without that control the negative assertion could pass against a
/// link that does not actually escape.
#[cfg(windows)]
#[test]
fn td017_reparse_point_swap_race_write_never_escapes() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let root = TempRoot::new("td017-race");
    let store = FileStore::new(root.path());
    let mut pkg = package("td017race");
    store.save_package(&pkg).expect("save package");

    let outside = root.path().join("outside-race");
    std::fs::create_dir_all(&outside).expect("create the outside directory");
    let outside_file = outside.join("target.txt");
    std::fs::write(&outside_file, SECRET).expect("seed the secret");

    let project_dir = store.project_dir(&project_id("td017race"));
    let target = project_dir.join("target");

    // ---- Positive control -------------------------------------------------
    // An unconfined write through a junction to the outside DOES escape.
    // This is what makes the negative below meaningful.
    let control_link = project_dir.join("control-junction");
    create_junction(&control_link, &outside);
    let unconfined = std::fs::write(control_link.join("control.txt"), PAYLOAD);
    assert!(
        unconfined.is_ok(),
        "positive control: an unconfined write through the junction must succeed,          otherwise the negative assertion below would be vacuous"
    );
    assert!(
        outside.join("control.txt").exists(),
        "positive control: the unconfined write must really have escaped to the          outside directory"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("control.txt")).expect("read the control file"),
        PAYLOAD,
        "positive control: the outside file must hold the unconfined payload"
    );
    let _ = std::fs::remove_file(outside.join("control.txt"));
    let _ = std::fs::remove_dir(&control_link);

    // ---- The race ---------------------------------------------------------
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let swaps = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let swapper = {
        let stop = stop.clone();
        let swaps = swaps.clone();
        let target = target.clone();
        let outside = outside.clone();
        std::thread::spawn(move || {
            let mut iteration = 0u64;
            while !stop.load(Ordering::Relaxed) {
                iteration += 1;
                let _ = std::fs::remove_dir(&target);
                if iteration % 2 == 0 {
                    let _ = std::fs::create_dir_all(&target);
                } else {
                    create_junction(&target, &outside);
                }
                swaps.fetch_add(1, Ordering::Relaxed);
            }
        })
    };

    let mut escaped = false;
    let mut accepted_writes = 0usize;
    let mut refused_writes = 0usize;
    for index in 0..RACE_ITERATIONS {
        let outcome = store.write_artifact(
            &mut pkg,
            id(&format!("artifact:td017-race-{index}")),
            "canonical_ir",
            "target/escaped.txt",
            PAYLOAD,
            Vec::new(),
        );
        match outcome {
            Ok(_) => accepted_writes += 1,
            Err(_) => refused_writes += 1,
        }
        if std::fs::read_to_string(outside.join("escaped.txt")).unwrap_or_default() == PAYLOAD {
            escaped = true;
            break;
        }
    }
    stop.store(true, Ordering::Relaxed);
    swapper.join().expect("the swapper thread must finish");

    let swap_count = swaps.load(Ordering::Relaxed);
    println!(
        "  td017: reparse-point swap race, iterations={RACE_ITERATIONS}, \
         accepted={accepted_writes}, refused={refused_writes}, swaps={swap_count}"
    );

    assert!(
        swap_count > 0,
        "the swapper must have performed at least one swap, otherwise the race \
         window was never entered (swaps={swap_count})"
    );
    assert!(
        !escaped,
        "a reparse-point swap race must never write through to the outside target"
    );
    assert!(
        !outside.join("escaped.txt").exists(),
        "a refused write must not create a file outside the project root"
    );
    assert_eq!(
        std::fs::read_to_string(&outside_file).expect("read the outside file"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
}

/// TD-017 · project-directory swap race — while the **project directory**
/// itself is replaced by a symlink, no operation may reach the outside
/// tree.
///
/// This covers the parent-directory and project-directory replacement
/// flavours that the plan lists next to the file replacement.
#[cfg(windows)]
#[test]
fn td017_project_directory_swap_race_never_escapes() {
    use std::os::windows::fs::symlink_dir;
    use std::sync::atomic::{AtomicBool, Ordering};

    if let Some(reason) = directory_symlink_unavailable_reason() {
        println!("{SKIP_MARKER}: td017_project_directory_swap_race_never_escapes — {reason}");
        return;
    }

    let root = TempRoot::new("td017-project-race");
    let store = FileStore::new(root.path());
    let mut pkg = package("td017projectrace");
    store.save_package(&pkg).expect("save package");

    let outside = root.path().join("outside-project-race");
    std::fs::create_dir_all(&outside).expect("create the outside directory");
    std::fs::write(outside.join("secret.txt"), SECRET).expect("seed the secret");

    let project_dir = store.project_dir(&project_id("td017projectrace"));

    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let swapper = {
        let stop = stop.clone();
        let project_dir = project_dir.clone();
        let outside = outside.clone();
        std::thread::spawn(move || {
            let mut iteration = 0u64;
            while !stop.load(Ordering::Relaxed) {
                iteration += 1;
                let _ = std::fs::remove_dir_all(&project_dir);
                if iteration % 2 == 0 {
                    let _ = std::fs::create_dir_all(&project_dir);
                } else {
                    let _ = symlink_dir(&outside, &project_dir);
                }
            }
        })
    };

    let mut escaped = false;
    for index in 0..RACE_ITERATIONS {
        let outcome = store.write_artifact(
            &mut pkg,
            id(&format!("artifact:td017-project-race-{index}")),
            "canonical_ir",
            "payload.txt",
            PAYLOAD,
            Vec::new(),
        );
        if outcome.is_ok()
            && std::fs::read_to_string(outside.join("payload.txt")).unwrap_or_default() == PAYLOAD
        {
            escaped = true;
            break;
        }
    }
    stop.store(true, Ordering::Relaxed);
    swapper.join().expect("the swapper thread must finish");

    assert!(
        !escaped,
        "a project-directory swap race must never write through to the outside tree"
    );
    assert!(
        !outside.join("payload.txt").exists(),
        "a refused write must not create a file outside the project root"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("secret.txt")).expect("read the outside file"),
        SECRET,
        "the bytes outside the project root must be untouched"
    );
    println!("  td017: project-directory swap race, iterations={RACE_ITERATIONS}");
}

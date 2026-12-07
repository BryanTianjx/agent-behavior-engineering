//! `abe-storage` integration tests: file package storage and the SQLite local index.
//!
//! Three categories of cases are covered:
//! - Positive: manifest round-trip, artifact persistence and registration in the artifact graph, index upsert and digests;
//! - Negative: reading a non-existent project and opening an unusable index path must fail;
//! - Boundary: empty root directory, idempotence of repeated upserts, digests independent of insertion order.
//!
//! ABE-ADR-003: file packages are authoritative storage and SQLite is only an index / state store -- these tests assert each accordingly,
//! without treating index conclusions as a source of behavioral facts.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use abe_core::{Digest, StableId, Version};
use abe_project::{
    ArtifactNode, ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest,
    ProjectPackage, RequiredCheck, ToolchainVersions,
};
use abe_storage::{FileStore, IndexRow, SqliteIndex};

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
            "abe-storage-it-{tag}-{}-{nanos}",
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

fn manifest(project: &str) -> ProjectManifest {
    ProjectManifest {
        id: id(&format!("project:{project}")),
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
            msc: Some("generated/msc/".to_string()),
            sdl: None,
            bpmn: None,
        },
        toolchain: ToolchainVersions {
            abe_version: "0.1.0".to_string(),
            backends: BTreeMap::new(),
        },
        assurance: AssurancePolicy {
            required_checks: vec![RequiredCheck::Schema, RequiredCheck::Semantic],
        },
    }
}

fn package(project: &str) -> ProjectPackage {
    ProjectPackage {
        manifest: manifest(project),
        artifact_graph: Default::default(),
    }
}

fn index_row(artifact_id: &str, digest: &str) -> IndexRow {
    IndexRow {
        project_id: String::new(),
        artifact_id: artifact_id.to_string(),
        artifact_kind: "msc".to_string(),
        relative_path: format!("generated/msc/{artifact_id}.msc"),
        digest: digest.to_string(),
    }
}

#[test]
fn positive_file_store_saves_and_loads_manifest() {
    let root = TempRoot::new("roundtrip");
    let store = FileStore::new(root.path());
    let package = package("tool-agent");

    let stored = store.save_package(&package).expect("save package");
    assert_eq!(stored.manifest, package.manifest);
    assert_eq!(
        store
            .load_manifest("project:tool-agent")
            .expect("load manifest"),
        package.manifest
    );

    let expected_path = store
        .project_dir("project:tool-agent")
        .join("abe.project.yaml");
    assert_eq!(Path::new(&stored.package_path), expected_path);
    assert!(
        expected_path.is_file(),
        "The manifest must actually be persisted to disk"
    );

    let on_disk = std::fs::read_to_string(&expected_path).expect("read manifest");
    assert_eq!(
        stored.digest,
        Digest::of_str(&on_disk),
        "The digest must correspond to the on-disk content"
    );
    assert!(on_disk.contains("tool-agent project"));
    assert_eq!(
        store.project_dir("project:tool-agent"),
        expected_path.parent().expect("parent")
    );
}

#[test]
fn positive_file_store_lists_saved_projects_in_sorted_order() {
    let root = TempRoot::new("list");
    let store = FileStore::new(root.path());
    store.save_package(&package("zeta")).expect("save zeta");
    store.save_package(&package("alpha")).expect("save alpha");

    #[cfg(unix)]
    let expected = vec!["project:alpha".to_string(), "project:zeta".to_string()];
    #[cfg(windows)]
    let expected = vec!["project_alpha".to_string(), "project_zeta".to_string()];

    assert_eq!(store.list_projects().expect("list projects"), expected);
}

#[test]
fn negative_load_manifest_of_unknown_project_fails() {
    let root = TempRoot::new("missing");
    let store = FileStore::new(root.path());

    let error = store
        .load_manifest("project:nope")
        .expect_err("unknown project must fail, not return a default manifest");
    assert!(error.to_string().contains("cannot read"), "Actual: {error}");
}

#[test]
fn positive_write_artifact_registers_node_and_graph_downstream() {
    let root = TempRoot::new("artifact");
    let store = FileStore::new(root.path());
    let mut package = package("tool-agent");
    store.save_package(&package).expect("save package");

    let ir_node = store
        .write_artifact(
            &mut package,
            id("artifact:ir"),
            "canonical_ir",
            "canonical-ir.json",
            "{\"package_id\":\"pkg:tool-agent\"}",
            Vec::new(),
        )
        .expect("write ir artifact");
    let msc_node = store
        .write_artifact(
            &mut package,
            id("artifact:msc"),
            "msc",
            "generated/msc/tool-flow.msc",
            "agent => tool : READ_REQUEST",
            vec![id("artifact:ir")],
        )
        .expect("write msc artifact");

    assert_eq!(
        ir_node.digest,
        Digest::of_str("{\"package_id\":\"pkg:tool-agent\"}")
    );
    assert_eq!(package.artifact_graph.len(), 2);
    assert!(package.artifact_graph.get("artifact:msc").is_some());
    assert_eq!(
        package.artifact_graph.downstream_of("artifact:ir"),
        vec![&msc_node]
    );

    let written = store
        .project_dir("project:tool-agent")
        .join("generated/msc/tool-flow.msc");
    assert_eq!(
        std::fs::read_to_string(&written).expect("artifact readable"),
        "agent => tool : READ_REQUEST"
    );

    // Consistent with the public structure of ArtifactNode: paths and provenance are traceable
    let node: &ArtifactNode = package
        .artifact_graph
        .get("artifact:msc")
        .expect("msc node exists");
    assert_eq!(node.relative_path, "generated/msc/tool-flow.msc");
    assert_eq!(node.derived_from, vec![id("artifact:ir")]);
}

#[test]
fn boundary_list_projects_on_missing_root_returns_empty() {
    let root = TempRoot::new("empty-root");
    let store = FileStore::new(root.path().join("does-not-exist"));

    assert!(
        store
            .list_projects()
            .expect("missing root is not an error")
            .is_empty(),
        "A non-existent root directory should return an empty list, not an error or a fabricated project"
    );
}

#[test]
fn positive_sqlite_index_upsert_and_list_are_isolated_per_project() {
    let index = SqliteIndex::in_memory().expect("in-memory index");
    let project_a = id("project:a");
    let project_b = id("project:b");

    index
        .upsert(&project_a, &index_row("artifact:msc", "aaa"))
        .expect("upsert a");
    index
        .upsert(&project_a, &index_row("artifact:sdl", "bbb"))
        .expect("upsert a2");
    index
        .upsert(&project_b, &index_row("artifact:bpmn", "ccc"))
        .expect("upsert b");

    let rows_a = index.list(&project_a).expect("list a");
    let ids: Vec<&str> = rows_a.iter().map(|r| r.artifact_id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["artifact:msc", "artifact:sdl"],
        "Must be sorted by artifact_id"
    );
    assert!(rows_a.iter().all(|r| r.project_id == "project:a"));
    assert_eq!(index.list(&project_b).expect("list b").len(), 1);
    assert!(index
        .list(&id("project:none"))
        .expect("list none")
        .is_empty());
}

#[test]
fn positive_sqlite_index_upsert_is_idempotent_and_updates_digest() {
    let index = SqliteIndex::in_memory().expect("in-memory index");
    let project = id("project:a");

    index
        .upsert(&project, &index_row("artifact:msc", "old"))
        .expect("first upsert");
    index
        .upsert(&project, &index_row("artifact:msc", "new"))
        .expect("second upsert");

    let rows = index.list(&project).expect("list");
    assert_eq!(
        rows.len(),
        1,
        "Repeated registration of the same artifact must not produce multiple rows"
    );
    assert_eq!(
        rows[0].digest, "new",
        "Repeated registration must update to the latest digest"
    );
}

#[test]
fn boundary_sqlite_project_digest_is_order_independent() {
    let project = id("project:a");

    let first = SqliteIndex::in_memory().expect("index one");
    first
        .upsert(&project, &index_row("artifact:b", "bbb"))
        .expect("b");
    first
        .upsert(&project, &index_row("artifact:a", "aaa"))
        .expect("a");

    let second = SqliteIndex::in_memory().expect("index two");
    second
        .upsert(&project, &index_row("artifact:a", "aaa"))
        .expect("a");
    second
        .upsert(&project, &index_row("artifact:b", "bbb"))
        .expect("b");

    let digest_one = first.project_digest(&project).expect("digest one");
    let digest_two = second.project_digest(&project).expect("digest two");
    assert_eq!(
        digest_one, digest_two,
        "The project digest must be independent of registration order"
    );
    assert_eq!(digest_one, Digest::of_str("artifact:a:aaa\nartifact:b:bbb"));

    let empty = SqliteIndex::in_memory().expect("empty index");
    assert_eq!(
        empty.project_digest(&project).expect("empty digest"),
        Digest::of_str(""),
        "An empty project digest must correspond to empty content"
    );
}

#[test]
fn negative_sqlite_open_in_missing_directory_fails() {
    let root = TempRoot::new("sqlite");
    let unusable = root.path().join("no-such-dir").join("index.db");

    let error = match SqliteIndex::open(&unusable) {
        Ok(_) => panic!("unusable path must fail, not silently create an index"),
        Err(error) => error,
    };
    assert!(
        error.to_string().contains("cannot open sqlite index"),
        "Actual: {error}"
    );
}

// ---------------------------------------------------------------------------
// Audit ABE-014: writes must be atomic replacements
// ---------------------------------------------------------------------------

/// Helper: count temporary files (`.name.tmp-*`) in the directory with the same name as the target.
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
fn atomic_write_replaces_content_and_leaves_no_temp_file() {
    let root = TempRoot::new("atomic");
    let target = root.path().join("report.json");

    FileStore::atomic_write(&target, b"first").expect("write first");
    assert_eq!(
        std::fs::read_to_string(&target).expect("read first"),
        "first"
    );

    // Overwrite: content must be replaced wholesale, not truncated and rewritten
    FileStore::atomic_write(&target, b"second-and-longer").expect("write second");
    assert_eq!(
        std::fs::read_to_string(&target).expect("read second"),
        "second-and-longer"
    );

    assert!(
        temp_files(root.path(), "report.json").is_empty(),
        "The success path must leave no temporary files: {:?}",
        temp_files(root.path(), "report.json")
    );
}

#[test]
fn atomic_write_failure_leaves_target_and_no_temp_file() {
    let root = TempRoot::new("atomic-fail");
    let dir = root.path().join("locked");
    std::fs::create_dir_all(&dir).expect("create dir");
    let target = dir.join("report.json");
    FileStore::atomic_write(&target, b"original").expect("seed write");

    // Read-only directory: temporary file cannot be created -> must fail, not silently write through
    #[cfg(unix)]
    let mut perms = std::fs::metadata(&dir).expect("stat dir").permissions();
    #[cfg(not(unix))]
    let perms = std::fs::metadata(&dir).expect("stat dir").permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(0o500);
    }
    std::fs::set_permissions(&dir, perms).expect("chmod dir");

    let result = FileStore::atomic_write(&target, b"nope");

    // Restore permissions first so the temporary directory can be cleaned up
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dir).expect("stat dir").permissions();
        perms.set_mode(0o700);
        std::fs::set_permissions(&dir, perms).expect("restore chmod");
    }

    if result.is_ok() {
        // Under the root user a read-only directory is still writable; in that case "write succeeded" is not a defect,
        // but the test still requires that no temporary files remain.
        assert!(temp_files(&dir, "report.json").is_empty());
        return;
    }

    assert_eq!(
        std::fs::read_to_string(&target).expect("read original"),
        "original",
        "On failure the target file must retain its original content"
    );
    assert!(
        temp_files(&dir, "report.json").is_empty(),
        "The failure path must clean up temporary files: {:?}",
        temp_files(&dir, "report.json")
    );
}

#[test]
fn save_package_overwrite_is_atomic_and_digest_matches_disk() {
    let root = TempRoot::new("atomic-package");
    let store = FileStore::new(root.path());
    let mut package = package("tool-agent");

    store.save_package(&package).expect("first save");
    package.manifest.name = "tool-agent project (renamed)".to_string();
    let stored = store.save_package(&package).expect("second save");

    let dir = store.project_dir("project:tool-agent");
    let on_disk = std::fs::read_to_string(dir.join("abe.project.yaml")).expect("read manifest");
    assert_eq!(
        stored.digest,
        Digest::of_str(&on_disk),
        "The digest must correspond to the on-disk content after overwrite"
    );
    assert!(
        on_disk.contains("renamed"),
        "The overwrite must take effect: {on_disk}"
    );
    assert!(
        temp_files(&dir, "abe.project.yaml").is_empty(),
        "An overwrite must leave no temporary files"
    );
}

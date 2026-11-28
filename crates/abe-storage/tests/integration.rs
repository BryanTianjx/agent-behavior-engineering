//! `abe-storage` 集成测试：文件包存储与 SQLite 本地索引。
//!
//! 覆盖三类用例：
//! - 正向：manifest 往返、产物落盘并登记到产物图、索引 upsert 与摘要；
//! - 负向：读取不存在的项目、打开不可用的索引路径必须失败；
//! - 边界：空根目录、重复 upsert 幂等、摘要与插入顺序无关。
//!
//! ABE-ADR-003：文件包是权威存储，SQLite 仅作索引 / 状态存储 —— 本测试据此
//! 分别断言两者，不把索引结论当成行为事实来源。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use abe_core::{Digest, StableId, Version};
use abe_project::{
    ArtifactNode, ArtifactPaths, AssurancePolicy, BehaviorProfileRef, ProjectManifest,
    ProjectPackage, RequiredCheck, ToolchainVersions,
};
use abe_storage::{FileStore, IndexRow, SqliteIndex};

/// 测试用临时根目录，离开作用域即删除。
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

    let expected_path = root
        .path()
        .join("project:tool-agent")
        .join("abe.project.yaml");
    assert_eq!(Path::new(&stored.package_path), expected_path);
    assert!(expected_path.is_file(), "manifest 必须真的落盘");

    let on_disk = std::fs::read_to_string(&expected_path).expect("read manifest");
    assert_eq!(
        stored.digest,
        Digest::of_str(&on_disk),
        "摘要必须对应磁盘内容"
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

    assert_eq!(
        store.list_projects().expect("list projects"),
        vec!["project:alpha".to_string(), "project:zeta".to_string()]
    );
}

#[test]
fn negative_load_manifest_of_unknown_project_fails() {
    let root = TempRoot::new("missing");
    let store = FileStore::new(root.path());

    let error = store
        .load_manifest("project:nope")
        .expect_err("unknown project must fail, not return a default manifest");
    assert!(error.to_string().contains("cannot read"), "实际：{error}");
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

    let written = root
        .path()
        .join("project:tool-agent")
        .join("generated/msc/tool-flow.msc");
    assert_eq!(
        std::fs::read_to_string(&written).expect("artifact readable"),
        "agent => tool : READ_REQUEST"
    );

    // 与 ArtifactNode 的公开结构一致：路径与来源可回溯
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
        "根目录不存在时应返回空列表，而不是报错或伪造项目"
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
        "必须按 artifact_id 排序"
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
    assert_eq!(rows.len(), 1, "同一产物重复登记不得产生多行");
    assert_eq!(rows[0].digest, "new", "重复登记必须更新为最新摘要");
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
    assert_eq!(digest_one, digest_two, "项目摘要必须与登记顺序无关");
    assert_eq!(digest_one, Digest::of_str("artifact:a:aaa\nartifact:b:bbb"));

    let empty = SqliteIndex::in_memory().expect("empty index");
    assert_eq!(
        empty.project_digest(&project).expect("empty digest"),
        Digest::of_str(""),
        "空项目摘要必须对应空内容"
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
        "实际：{error}"
    );
}

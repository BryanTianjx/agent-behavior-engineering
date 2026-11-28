//! `abe-schema` 集成测试：Schema 版本注册、加载限额与结构校验。
//!
//! 覆盖三类用例：
//! - 正向：注册多个版本 / 加载真实 Schema / 合法实例通过；
//! - 负向：重复注册、超大 Schema、超深 Schema、非法 Schema 文档、缺字段实例；
//! - 边界：深度恰好等于上限、空实例、未知 Schema 名。
//!
//! 结构校验与语义校验分离（ABE-ENG-001 §4）：本测试只断言结构层结论。

use std::path::{Path, PathBuf};

use abe_core::Version;
use abe_schema::{SchemaLoader, SchemaRegistry, SchemaSource, SchemaValidator, SchemaVersion};
use serde_json::{json, Value};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn entry(name: &str, version: &str, path: &str) -> SchemaVersion {
    SchemaVersion {
        version: Version::parse(version).expect("valid version"),
        schema_name: name.to_string(),
        relative_path: path.to_string(),
    }
}

fn real_schema() -> Value {
    let path = repo_root().join("schemas/canonical-ir/v0.1/canonical-ir.schema.json");
    let raw = std::fs::read_to_string(&path).expect("schema file readable");
    serde_json::from_str(&raw).expect("schema parses as json")
}

fn shipped_example() -> Value {
    let path = repo_root().join("examples/tool-agent/canonical-ir.json");
    let raw = std::fs::read_to_string(&path).expect("example readable");
    serde_json::from_str(&raw).expect("example parses as json")
}

#[test]
fn positive_registry_orders_versions_and_finds_latest() {
    let mut registry = SchemaRegistry::new();
    registry
        .register(entry(
            "canonical-ir",
            "0.3.0",
            "v0.3/canonical-ir.schema.json",
        ))
        .expect("register 0.3.0");
    registry
        .register(entry(
            "canonical-ir",
            "0.1.0",
            "v0.1/canonical-ir.schema.json",
        ))
        .expect("register 0.1.0");
    registry
        .register(entry(
            "canonical-ir",
            "0.2.0",
            "v0.2/canonical-ir.schema.json",
        ))
        .expect("register 0.2.0");

    let versions: Vec<String> = registry
        .versions("canonical-ir")
        .iter()
        .map(|v| v.version.to_string())
        .collect();
    assert_eq!(versions, vec!["0.1.0", "0.2.0", "0.3.0"]);

    let latest = registry.latest("canonical-ir").expect("latest exists");
    assert_eq!(latest.version.to_string(), "0.3.0");

    let exact = registry
        .get("canonical-ir", &Version::parse("0.2.0").expect("version"))
        .expect("exact version exists");
    assert_eq!(exact.relative_path, "v0.2/canonical-ir.schema.json");
    assert_eq!(registry.names(), vec!["canonical-ir"]);
}

#[test]
fn negative_registry_rejects_duplicate_version() {
    let mut registry = SchemaRegistry::new();
    registry
        .register(entry("canonical-ir", "0.1.0", "v0.1/a.json"))
        .expect("first registration succeeds");

    let error = registry
        .register(entry("canonical-ir", "0.1.0", "v0.1/b.json"))
        .expect_err("duplicate version must be rejected");
    assert!(
        error.to_string().contains("already registered"),
        "错误信息应说明重复注册：{error}"
    );
    assert_eq!(registry.versions("canonical-ir").len(), 1);
}

#[test]
fn boundary_registry_unknown_names_are_empty_not_errors() {
    let registry = SchemaRegistry::new();

    assert!(registry.get("missing", &Version::new(0, 1, 0)).is_none());
    assert!(registry.latest("missing").is_none());
    assert!(registry.versions("missing").is_empty());
    assert!(registry.names().is_empty());
}

#[test]
fn positive_loader_reads_schema_from_disk_and_embedded_source() {
    let loader = SchemaLoader::new();
    let file_source = SchemaSource::File {
        name: "canonical-ir".to_string(),
        path: repo_root().join("schemas/canonical-ir/v0.1/canonical-ir.schema.json"),
    };
    let loaded = loader.load(&file_source).expect("schema loads from disk");
    assert!(loaded.get("properties").is_some());

    let embedded = SchemaSource::Embedded {
        name: "inline".to_string(),
        content: r#"{"type":"object","required":["id"]}"#.to_string(),
    };
    let inlined = loader.load(&embedded).expect("embedded schema loads");
    assert_eq!(inlined["type"], json!("object"));
}

#[test]
fn negative_loader_rejects_oversized_schema() {
    let loader = SchemaLoader {
        max_bytes: 8,
        ..SchemaLoader::default()
    };
    let error = loader
        .parse(r#"{"type":"object","required":["id"]}"#)
        .expect_err("oversized schema must be rejected");
    assert!(
        error.to_string().contains("exceeds maximum size"),
        "错误信息应说明体积超限：{error}"
    );
}

#[test]
fn negative_loader_rejects_excess_nesting_depth() {
    let loader = SchemaLoader {
        max_depth: 3,
        ..SchemaLoader::default()
    };
    // 深度：object(1) + object(1) + object(1) + leaf(1) = 4 > 3
    let error = loader
        .parse(r#"{"a":{"b":{"c":1}}}"#)
        .expect_err("too deep schema must be rejected");
    assert!(
        error.to_string().contains("nesting depth"),
        "错误信息应说明嵌套过深：{error}"
    );
}

#[test]
fn negative_loader_rejects_missing_file_and_invalid_json() {
    let loader = SchemaLoader::new();
    let missing = SchemaSource::File {
        name: "missing".to_string(),
        path: repo_root().join("schemas/definitely-not-here.json"),
    };
    let error = loader.load(&missing).expect_err("missing file must fail");
    assert!(error.to_string().contains("cannot stat"), "实际：{error}");

    let error = loader
        .parse("{not json")
        .expect_err("invalid json must fail");
    assert!(
        error.to_string().contains("invalid schema json"),
        "实际：{error}"
    );
}

#[test]
fn boundary_loader_accepts_depth_equal_to_limit() {
    let loader = SchemaLoader {
        max_depth: 4,
        ..SchemaLoader::default()
    };
    loader
        .parse(r#"{"a":{"b":{"c":1}}}"#)
        .expect("depth == max_depth must be accepted");
}

#[test]
fn positive_real_schema_accepts_shipped_valid_example() {
    let validator = SchemaValidator::new("canonical-ir/v0.1", real_schema());
    let report = validator.validate(&shipped_example());

    assert!(report.passed, "合法示例不得有 error 级结构诊断");
    assert!(
        report.diagnostics.is_empty(),
        "合法示例不应产生任何结构诊断：{:?}",
        report.diagnostics
    );
}

#[test]
fn negative_real_schema_rejects_missing_required_field() {
    let mut instance = shipped_example();
    instance
        .as_object_mut()
        .expect("example is an object")
        .remove("states");

    let validator = SchemaValidator::new("canonical-ir/v0.1", real_schema());
    let report = validator.validate(&instance);

    assert!(!report.passed, "缺少 required 字段必须判定失败");
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-SCHEMA-001"),
        "应产生 ABE-SCHEMA-001：{:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("states")),
        "诊断消息应指出缺失的 `states` 字段：{:?}",
        report.diagnostics
    );
}

#[test]
fn boundary_real_schema_rejects_empty_instance_with_one_error_per_required_field() {
    let validator = SchemaValidator::new("canonical-ir/v0.1", real_schema());
    let report = validator.validate(&json!({}));

    assert!(!report.passed);
    // 必需字段：package_id、schema_version、behavior_version、project_id、
    // agent_definition、states、transitions
    assert_eq!(
        report.diagnostics.len(),
        7,
        "空实例应对每个 required 字段各产生一条诊断"
    );
    assert!(report
        .diagnostics
        .iter()
        .all(|d| d.code.to_string() == "ABE-SCHEMA-001"));
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.source_artifact_ref.as_deref() == Some("canonical-ir/v0.1")));
}

#[test]
fn negative_invalid_schema_document_is_reported_not_silently_passed() {
    let validator = SchemaValidator::new("broken/v0.1", json!({"type": 5}));
    let report = validator.validate(&json!({}));

    assert!(!report.passed, "非法 Schema 不得判定通过");
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-SCHEMA-900"),
        "应产生 ABE-SCHEMA-900：{:?}",
        report.diagnostics
    );
    assert!(validator.primary_location().is_none());
}

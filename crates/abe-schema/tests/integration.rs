//! `abe-schema` integration tests: Schema version registration, load limits, and structural validation.
//!
//! Covers three categories of cases:
//! - Positive: register multiple versions / load a real Schema / a valid instance passes;
//! - Negative: duplicate registration, oversized Schema, over-deep Schema, invalid Schema document, instance with missing fields;
//! - Boundary: depth exactly at the limit, empty instance, unknown Schema name.
//!
//! Structural and semantic validation are separated (ABE-ENG-001 §4): this test only asserts structural-layer conclusions.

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
        "The error message should explain duplicate registration: {error}"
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
        "The error message should explain the size limit violation: {error}"
    );
}

#[test]
fn negative_loader_rejects_excess_nesting_depth() {
    let loader = SchemaLoader {
        max_depth: 3,
        ..SchemaLoader::default()
    };
    // Depth: object(1) + object(1) + object(1) + leaf(1) = 4 > 3
    let error = loader
        .parse(r#"{"a":{"b":{"c":1}}}"#)
        .expect_err("too deep schema must be rejected");
    assert!(
        error.to_string().contains("nesting depth"),
        "The error message should explain excessive nesting: {error}"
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
    assert!(error.to_string().contains("cannot stat"), "actual: {error}");

    let error = loader
        .parse("{not json")
        .expect_err("invalid json must fail");
    assert!(
        error.to_string().contains("invalid schema json"),
        "actual: {error}"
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

    assert!(
        report.passed,
        "A valid example must not have Error-level structural diagnostics"
    );
    assert!(
        report.diagnostics.is_empty(),
        "A valid example should not produce any structural diagnostics: {:?}",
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

    assert!(
        !report.passed,
        "A missing required field must be judged a failure"
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-SCHEMA-001"),
        "Should produce ABE-SCHEMA-001: {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("states")),
        "The diagnostic message should point out the missing `states` field: {:?}",
        report.diagnostics
    );
}

#[test]
fn boundary_real_schema_rejects_empty_instance_with_one_error_per_required_field() {
    let validator = SchemaValidator::new("canonical-ir/v0.1", real_schema());
    let report = validator.validate(&json!({}));

    assert!(!report.passed);
    // Required fields: package_id, schema_version, behavior_version, project_id,
    // agent_definition, states, transitions
    assert_eq!(
        report.diagnostics.len(),
        7,
        "An empty instance should produce one diagnostic for each required field"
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

    assert!(
        !report.passed,
        "An invalid Schema must not be judged as passing"
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.to_string() == "ABE-SCHEMA-900"),
        "Should produce ABE-SCHEMA-900: {:?}",
        report.diagnostics
    );
    assert!(validator.primary_location().is_none());
}

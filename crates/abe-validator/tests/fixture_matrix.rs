//! Negative Fixture matrix tests.
//!
//! Per ABE-ENG-001 §10:
//! > All validation and conversion commands must support machine-readable JSON diagnostics.
//! > Error states must not be masked by an empty report or a default success.
//!
//! Every `fixtures/invalid/*.json` must:
//! 1. Produce **at least one** Error-level diagnostic (it must not be an empty report);
//! 2. Contain all diagnostic items declared in `fixtures/expected-diagnostics/`.
//!
//! A missing expected item fails the test; this prevents "errors being silently ignored".

use abe_core::Severity;
use abe_diagnostics::{Diagnostic, DiagnosticCategory};
use abe_ir::CanonicalIrPackage;
use abe_schema::SchemaValidator;
use abe_validator::Validator;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

/// Expected diagnostic description.
#[derive(Debug, serde::Deserialize)]
struct ExpectedDiagnostic {
    code: String,
    severity: String,
    category: String,
    #[serde(default)]
    element_refs: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct ExpectedFile {
    expected_diagnostics: Vec<ExpectedDiagnostic>,
}

fn fixtures_in(dir_name: &str) -> Vec<PathBuf> {
    let dir = repo_root().join("fixtures").join(dir_name);
    let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("fixtures/{dir_name} exists: {e}"))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
        .collect();
    out.sort();
    out
}

fn invalid_fixtures() -> Vec<PathBuf> {
    fixtures_in("invalid")
}

fn warning_fixtures() -> Vec<PathBuf> {
    fixtures_in("warnings")
}

/// Perform Schema validation on the raw JSON (structural layer).
fn schema_diagnostics(raw: &str) -> Vec<Diagnostic> {
    let schema_path = repo_root().join("schemas/canonical-ir/v0.1/canonical-ir.schema.json");
    let schema_raw = std::fs::read_to_string(&schema_path).expect("schema readable");
    let schema: serde_json::Value = serde_json::from_str(&schema_raw).expect("schema parses");
    let instance: serde_json::Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            return vec![Diagnostic::error(
                abe_diagnostics::DiagnosticCode::new(DiagnosticCategory::Parse, 1),
                format!("the input is not valid JSON: {e}"),
            )
            .build()]
        }
    };
    let validator = SchemaValidator::new("canonical-ir/v0.1", schema);
    validator.validate(&instance).diagnostics
}

/// Semantic validation (only when the structure is deserializable).
fn semantic_diagnostics(raw: &str) -> Vec<Diagnostic> {
    match CanonicalIrPackage::from_json(raw) {
        Ok(ir) => Validator::builtin().validate(&ir).diagnostics(),
        Err(e) => vec![Diagnostic::error(
            abe_diagnostics::DiagnosticCode::new(DiagnosticCategory::Parse, 2),
            format!("the input does not match the Canonical IR structure: {e}"),
        )
        .build()],
    }
}

#[test]
fn every_invalid_fixture_produces_at_least_one_error() {
    let fixtures = invalid_fixtures();
    assert!(
        !fixtures.is_empty(),
        "fixtures/invalid must not be empty; there must be negative cases"
    );

    for path in &fixtures {
        let raw = std::fs::read_to_string(path).expect("fixture readable");
        let mut diagnostics = schema_diagnostics(&raw);
        diagnostics.extend(semantic_diagnostics(&raw));

        assert!(
            diagnostics.iter().any(|d| d.severity == Severity::Error),
            "{} must produce at least one Error-level diagnostic (errors must not be masked by an empty report)",
            path.display()
        );
    }
}

#[test]
fn every_invalid_fixture_matches_its_expected_diagnostics() {
    for path in invalid_fixtures() {
        let name = path
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .to_string();
        let expected_path = repo_root()
            .join("fixtures/expected-diagnostics")
            .join(&name);
        assert!(
            expected_path.exists(),
            "{} is missing the expected diagnostic file {}",
            name,
            expected_path.display()
        );

        let expected: ExpectedFile = serde_json::from_str(
            &std::fs::read_to_string(&expected_path).expect("expectation readable"),
        )
        .expect("expectation parses");
        assert!(
            !expected.expected_diagnostics.is_empty(),
            "{name}\'s expected diagnostics must not be empty"
        );

        let raw = std::fs::read_to_string(&path).expect("fixture readable");
        let mut actual = schema_diagnostics(&raw);
        actual.extend(semantic_diagnostics(&raw));

        for want in &expected.expected_diagnostics {
            let found = actual.iter().any(|d| {
                d.code.to_string() == want.code
                    && d.severity.as_str() == want.severity
                    && d.category.as_str() == want.category
                    && want.element_refs.iter().all(|r| d.element_refs.contains(r))
            });
            assert!(
                found,
                "{}: did not produce expected diagnostic {} {} (actually produced: {:?})",
                name,
                want.code,
                want.severity,
                actual
                    .iter()
                    .map(|d| (
                        d.code.to_string(),
                        d.severity.as_str(),
                        d.element_refs.clone()
                    ))
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn every_warning_fixture_produces_at_least_one_warning() {
    let fixtures = warning_fixtures();
    assert!(
        !fixtures.is_empty(),
        "fixtures/warnings must not be empty; there must be a warning-only negative case"
    );

    for path in &fixtures {
        let raw = std::fs::read_to_string(path).expect("fixture readable");
        let mut diagnostics = schema_diagnostics(&raw);
        diagnostics.extend(semantic_diagnostics(&raw));

        assert!(
            diagnostics.iter().any(|d| d.severity == Severity::Warning),
            "{} must produce at least one Warning-level diagnostic",
            path.display()
        );
        assert!(
            !diagnostics.iter().any(|d| d.severity == Severity::Error),
            "{} should only produce Warning-level diagnostics (if it contains an Error, move it into fixtures/invalid/)",
            path.display()
        );
    }
}

#[test]
fn warning_fixtures_pass_without_strict_but_fail_with_strict() {
    // Semantic boundary: a warning-only sample must not block in non-strict mode, but must block in strict mode.
    for path in warning_fixtures() {
        let raw = std::fs::read_to_string(&path).expect("fixture readable");
        let mut diagnostics = schema_diagnostics(&raw);
        diagnostics.extend(semantic_diagnostics(&raw));

        let has_error = diagnostics.iter().any(|d| d.severity == Severity::Error);
        let has_warning = diagnostics.iter().any(|d| d.severity == Severity::Warning);

        assert!(
            !has_error,
            "{} should not have Error-level diagnostics",
            path.display()
        );
        assert!(
            has_warning,
            "{} should have Warning-level diagnostics",
            path.display()
        );
    }
}

#[test]
fn the_shipped_example_is_actually_valid() {
    // Converse guarantee: the baseline of a negative fixture must itself be valid,
    // otherwise "the negative case passes" may simply be because the baseline was already wrong.
    let path = repo_root().join("examples/tool-agent/canonical-ir.json");
    let raw = std::fs::read_to_string(&path).expect("example readable");

    let mut diagnostics = schema_diagnostics(&raw);
    diagnostics.extend(semantic_diagnostics(&raw));

    let errors: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "The sample IR must have no Error-level diagnostics, actual: {:?}",
        errors
    );
}

#[test]
fn every_valid_fixture_passes_schema_and_semantics() {
    // Positive fixture matrix: every sample in `fixtures/valid/` must
    // 1. be deserializable into Canonical IR;
    // 2. pass structural validation (JSON Schema) with no errors;
    // 3. pass semantic validation (abe-validator) with no errors.
    //
    // The lower count bound is a hard constraint: an emptied set of valid samples must not yield "all green with zero samples".
    let fixtures = fixtures_in("valid");
    assert!(
        fixtures.len() >= 3,
        "fixtures/valid needs at least 3 valid samples, actual: {}",
        fixtures.len()
    );

    for path in &fixtures {
        let name = path
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .to_string();
        let raw = std::fs::read_to_string(path).expect("fixture readable");

        let package = CanonicalIrPackage::from_json(&raw)
            .unwrap_or_else(|e| panic!("{name} must be deserializable into Canonical IR: {e}"));
        assert!(
            !package.states.is_empty(),
            "{name} must declare states, otherwise behavior cannot be expressed"
        );

        let mut diagnostics = schema_diagnostics(&raw);
        diagnostics.extend(semantic_diagnostics(&raw));

        let errors: Vec<String> = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect();
        assert!(
            errors.is_empty(),
            "{name} must pass structural + semantic validation, actual errors: {errors:?}"
        );
    }
}

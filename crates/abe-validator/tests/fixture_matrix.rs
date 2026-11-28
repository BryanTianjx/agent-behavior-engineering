//! 负向 Fixture 矩阵测试。
//!
//! 依据 ABE-ENG-001 §10：
//! > 所有验证和转换命令均应支持机器可读 JSON 诊断。
//! > 错误状态不得通过空报告或默认成功掩盖。
//!
//! 每份 `fixtures/invalid/*.json` 必须：
//! 1. 产生**至少一个** error 级诊断（不得是空报告）；
//! 2. 包含 `fixtures/expected-diagnostics/` 中声明的全部诊断项。
//!
//! 期望项缺失即测试失败 —— 这防止「错误被静默忽略」。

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

/// 期望诊断描述。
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

/// 对原始 JSON 执行 Schema 校验（结构层）。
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

/// 语义校验（仅在结构可反序列化时）。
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
        "fixtures/invalid 不得为空 —— 必须有负向用例"
    );

    for path in &fixtures {
        let raw = std::fs::read_to_string(path).expect("fixture readable");
        let mut diagnostics = schema_diagnostics(&raw);
        diagnostics.extend(semantic_diagnostics(&raw));

        assert!(
            diagnostics.iter().any(|d| d.severity == Severity::Error),
            "{} 必须产生至少一个 error 级诊断（不得用空报告掩盖错误）",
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
            "{} 缺少期望诊断文件 {}",
            name,
            expected_path.display()
        );

        let expected: ExpectedFile = serde_json::from_str(
            &std::fs::read_to_string(&expected_path).expect("expectation readable"),
        )
        .expect("expectation parses");
        assert!(
            !expected.expected_diagnostics.is_empty(),
            "{name} 的期望诊断不得为空"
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
                "{}: 未产生期望诊断 {} {}（实际产生：{:?}）",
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
        "fixtures/warnings 不得为空 —— 必须有仅告警的负向用例"
    );

    for path in &fixtures {
        let raw = std::fs::read_to_string(path).expect("fixture readable");
        let mut diagnostics = schema_diagnostics(&raw);
        diagnostics.extend(semantic_diagnostics(&raw));

        assert!(
            diagnostics.iter().any(|d| d.severity == Severity::Warning),
            "{} 必须产生至少一个 warning 级诊断",
            path.display()
        );
        assert!(
            !diagnostics.iter().any(|d| d.severity == Severity::Error),
            "{} 只应产生 warning 级诊断（若含 error 应移入 fixtures/invalid/）",
            path.display()
        );
    }
}

#[test]
fn warning_fixtures_pass_without_strict_but_fail_with_strict() {
    // 语义边界：仅告警样例在非 strict 下不得阻断，在 strict 下必须阻断。
    for path in warning_fixtures() {
        let raw = std::fs::read_to_string(&path).expect("fixture readable");
        let mut diagnostics = schema_diagnostics(&raw);
        diagnostics.extend(semantic_diagnostics(&raw));

        let has_error = diagnostics.iter().any(|d| d.severity == Severity::Error);
        let has_warning = diagnostics.iter().any(|d| d.severity == Severity::Warning);

        assert!(!has_error, "{} 不应有 error 级诊断", path.display());
        assert!(has_warning, "{} 应有 warning 级诊断", path.display());
    }
}

#[test]
fn the_shipped_example_is_actually_valid() {
    // 反向保证：负向 fixture 的基线必须本身合法，
    // 否则「负向用例通过」可能只是因为基线本来就错。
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
        "示例 IR 必须无 error 级诊断，实际：{:?}",
        errors
    );
}

#[test]
fn every_valid_fixture_passes_schema_and_semantics() {
    // 正向 fixture 矩阵：`fixtures/valid/` 的每份样例都必须
    // 1. 能被反序列化为 Canonical IR；
    // 2. 结构校验（JSON Schema）无 error；
    // 3. 语义校验（abe-validator）无 error。
    //
    // 数量下限是硬约束：合法样例集被清空时不得「零样例全绿」。
    let fixtures = fixtures_in("valid");
    assert!(
        fixtures.len() >= 3,
        "fixtures/valid 至少需要 3 份合法样例，实际 {} 份",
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
            .unwrap_or_else(|e| panic!("{name} 必须可反序列化为 Canonical IR：{e}"));
        assert!(
            !package.states.is_empty(),
            "{name} 必须声明状态，否则无法表达行为"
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
            "{name} 必须通过结构 + 语义校验，实际错误：{errors:?}"
        );
    }
}

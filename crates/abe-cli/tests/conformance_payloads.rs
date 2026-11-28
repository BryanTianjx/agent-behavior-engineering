//! `abe conformance --payload-root` 的入口级验收测试。
//!
//! 覆盖 t_19e646b0 的四条行为：
//! - 带载荷根 → 重算 `integrity_digest`：伪造载荷 → `ABE-CONF-016` + `NON_CONFORMANT`；
//! - 不带载荷根 → 保持信封层检查，并在 `assurance_note` 披露摘要未重算；
//! - 声明摘要覆盖的字节（诚实载荷）→ 不报伪造；
//! - 载荷根存在但某条 `payload_ref` 缺失 → `PARTIAL` + `ABE-CONF-016`（证据不完整）；
//! - 载荷根不存在 → 显式失败，不把「读不到载荷」伪装成检查结果。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_dir() -> PathBuf {
    repo_root().join("fixtures/conformance/forged-digest")
}

fn run_conformance(payload_root: Option<&Path>) -> Output {
    let contract = repo_root().join("examples/tool-agent/generated/tool-agent.contract.json");
    let fixture = fixture_dir();
    let mut command = Command::new(env!("CARGO_BIN_EXE_abe"));
    command
        .arg("conformance")
        .arg("--contract")
        .arg(contract)
        .arg("--events")
        .arg(fixture.join("events.json"))
        .arg("--evidence")
        .arg(fixture.join("evidence.json"))
        .arg("--json");
    if let Some(root) = payload_root {
        command.arg("--payload-root").arg(root);
    }
    command.output().expect("the abe binary is runnable")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// AC3：带载荷根时，改写过的载荷必须被判违规。
#[test]
fn forged_payload_is_non_conformant_with_a_payload_root() {
    let output = run_conformance(Some(&fixture_dir()));
    let text = stdout(&output);
    assert!(
        output.status.success(),
        "conformance 命令应正常退出，stderr: {}",
        stderr(&output)
    );
    assert!(
        text.contains("\"status\": \"NON_CONFORMANT\""),
        "带载荷根时应判 NON_CONFORMANT，实际输出：\n{text}"
    );
    assert!(
        text.contains("ABE-CONF-016"),
        "带载荷根时应报 ABE-CONF-016，实际输出：\n{text}"
    );
}

/// AC1：不给载荷根时行为不变，且必须披露摘要未重算。
#[test]
fn absent_payload_root_discloses_unverified_digest() {
    let output = run_conformance(None);
    let text = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        text.contains("NOT re-verified"),
        "未给载荷根时必须披露摘要未重算，实际输出：\n{text}"
    );
    assert!(
        !text.contains("ABE-CONF-016"),
        "未给载荷根时不该凭空报摘要不符，实际输出：\n{text}"
    );
}

/// AC4：反向保证 —— 声明摘要覆盖的字节不得被判伪造。
#[test]
fn digest_matching_payload_is_conformant() {
    let root = fixture_dir().join("digest-matching-payload");
    let output = run_conformance(Some(&root));
    let text = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        !text.contains("ABE-CONF-016"),
        "载荷与声明摘要一致时不得报伪造，实际输出：\n{text}"
    );
    assert!(
        text.contains("\"status\": \"CONFORMANT\""),
        "诚实载荷应判 CONFORMANT，实际输出：\n{text}"
    );
}

/// 载荷根存在但某条 `payload_ref` 缺失：证据不完整 → `PARTIAL` + `ABE-CONF-016`。
///
/// 钉住「载荷不可得 ≠ 摘要不符」：缺失只产生 error 级诊断与「部分符合」，
/// 不得升级成 `NON_CONFORMANT`（QA-001 文档漂移的回归防线）。
#[test]
fn missing_payload_reference_is_partial_not_non_conformant() {
    let honest = fixture_dir().join("digest-matching-payload/payload");
    let root = std::env::temp_dir().join(format!(
        "abe-conformance-missing-payload-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("payload")).expect("temp payload root is creatable");
    // 两份诚实载荷在位，只缺 `ev-tool-1` 引用的 `payload/tool-result.json`。
    for name in ["capability.json", "acceptance.json"] {
        std::fs::copy(honest.join(name), root.join("payload").join(name))
            .expect("honest payload is copyable");
    }

    let output = run_conformance(Some(&root));
    let _ = std::fs::remove_dir_all(&root);

    let printed = stdout(&output);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        printed.contains("\"status\": \"PARTIAL\""),
        "缺失载荷只能判 PARTIAL，实际输出：\n{printed}"
    );
    assert!(
        printed.contains("ABE-CONF-016"),
        "缺失载荷必须报 ABE-CONF-016，实际输出：\n{printed}"
    );
    assert!(
        printed.contains("is unavailable"),
        "诊断应说明载荷不可得，实际输出：\n{printed}"
    );
    assert!(
        !printed.contains("NON_CONFORMANT"),
        "载荷不可得不是违规，不得判 NON_CONFORMANT，实际输出：\n{printed}"
    );
}

/// 载荷根指向不存在的目录：调用错误必须显式失败。
#[test]
fn missing_payload_root_is_a_usage_error() {
    let output = run_conformance(Some(Path::new("/nonexistent/abe-payload-root")));
    assert!(
        !output.status.success(),
        "不存在的载荷根不得静默通过，stdout: {}",
        stdout(&output)
    );
    assert!(
        stderr(&output).contains("is not a directory"),
        "错误信息应说明载荷根无效，stderr: {}",
        stderr(&output)
    );
}

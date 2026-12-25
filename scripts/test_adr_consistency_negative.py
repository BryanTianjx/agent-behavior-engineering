#!/usr/bin/env python3
"""负面测试：验证 ADR 一致性检查器能捕获各种错误情况（Issue #15 / #116）。

测试用例：
1. Implemented 行缺少 code_path/commit
2. Tested 行缺少 test_path/ci_run
3. Verified 行缺少 verification_report
4. Released 行缺少 release
5. 代码路径不存在
6. Superseded ADR 仍标记为 Implemented/Tested/Verified/Released
7. 非法状态值
8. 伪造的 commit 哈希（不在仓库历史中）必须被拒绝 —— 「字段非空」不是证据
9. 不可核验的 CI 运行标识（自由文本）必须被拒绝
10. 仓库历史不可用时门禁必须失败，不能静默通过
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
CHECKER = REPO_ROOT / "scripts" / "check_adr_consistency.py"

FAILURES = 0

# ADR 表格中提交哈希列的占位符：写入前替换为临时仓库里真实存在的提交。
COMMIT_PLACEHOLDER = "{COMMIT}"

# 真实存在但与本仓库无关的提交哈希之外的伪造值。
FABRICATED_COMMIT = "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef"


def init_git_repo(root: Path) -> str:
    """在临时目录里建一个只有一个提交的 git 仓库，返回该提交的真实哈希。

    证据核验要问 git「这个提交存在吗」，所以负面测试必须在一个**真实仓库**
    上运行，否则每个用例都会因为「无法核验」而失败，掩盖真正的被测行为。
    """
    subprocess.run(["git", "init", "-q", str(root)], check=True, capture_output=True)
    # 至少要有一个被跟踪的文件，否则 git commit 无内容可提交。
    (root / "baseline.txt").write_text("baseline\n", encoding="utf-8")
    subprocess.run(["git", "-C", str(root), "add", "-A"], check=True, capture_output=True)
    subprocess.run(
        [
            "git",
            "-C",
            str(root),
            "-c",
            "user.email=adr-gate-test@example.invalid",
            "-c",
            "user.name=ADR Gate Test",
            "commit",
            "-q",
            "-m",
            "baseline",
        ],
        check=True,
        capture_output=True,
    )
    result = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "HEAD"],
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout.strip()


def run_checker_on(
    tmpdir: Path,
    adr_name: str,
    content: str,
    readme: str | None = None,
    git_repo: bool = True,
) -> tuple[int, str]:
    """在临时目录中写入一个 ADR 文件，运行检查器，返回 (exit_code, output)。"""
    adr_dir = tmpdir / "docs" / "adr"
    adr_dir.mkdir(parents=True, exist_ok=True)
    (adr_dir / adr_name).write_text(content, encoding="utf-8")

    # 也需要 README.md（检查器会读取它）
    if readme is None:
        readme = "# ADR 索引\n\n| ADR | 主题 | 生命周期状态 | 评审记录 |\n| --- | --- | --- | --- |\n"
    (adr_dir / "README.md").write_text(readme, encoding="utf-8")

    result = subprocess.run(
        [sys.executable, str(CHECKER)],
        cwd=tmpdir,
        capture_output=True,
        text=True,
        env={**os.environ, "ABE_REPO_ROOT": str(tmpdir)},
    )
    return result.returncode, result.stdout + result.stderr


def test_case(
    name: str,
    adr_content: str,
    expect_fail: bool = True,
    git_repo: bool = True,
) -> None:
    """在临时 git 仓库里跑一个用例，断言门禁的结论符合预期。"""
    global FAILURES
    with tempfile.TemporaryDirectory() as td:
        tmpdir = Path(td)
        # 始终先建一个真实仓库来取得**真实存在**的提交哈希；
        # git_repo=False 时再删掉 .git，模拟「仓库历史不可用」——
        # 这样被测行为是「无法核验」，而不是「哈希不存在」。
        commit = init_git_repo(tmpdir)
        if not git_repo:
            shutil.rmtree(tmpdir / ".git", ignore_errors=True)
        content = adr_content.replace(COMMIT_PLACEHOLDER, commit)
        code, output = run_checker_on(tmpdir, "ABE-ADR-999-test.md", content, git_repo=git_repo)
        passed = (code != 0) if expect_fail else (code == 0)
        status = "PASS" if passed else "FAIL"
        if status == "FAIL":
            FAILURES += 1
        print(f"  [{status}] {name}: exit_code={code}")
        if status == "FAIL":
            print(f"         output: {output[:300]}")


# 1. Implemented 缺少 commit
test_case(
    "Implemented 缺少 commit",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | Implemented | `crates/foo/src/lib.rs` | | | | |
""",
)

# 2. Tested 缺少 ci_run
test_case(
    "Tested 缺少 ci_run",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某测试 | Tested | `crates/foo/tests/lib.rs` | {COMMIT} | | | |
""",
)

# 3. Verified 缺少 verification_report
test_case(
    "Verified 缺少 verification_report",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某验证 | Verified | `crates/foo/src/lib.rs` | {COMMIT} | .github/workflows/ci.yml#quality | | |
""",
)

# 4. Released 缺少 release
test_case(
    "Released 缺少 release",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某发布 | Released | `crates/foo/src/lib.rs` | {COMMIT} | .github/workflows/ci.yml#quality | docs/audits/report.md | |
""",
)

# 5. 代码路径不存在
test_case(
    "代码路径不存在",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | Implemented | `crates/nonexistent/src/lib.rs` | {COMMIT} | .github/workflows/ci.yml#quality | | v0.1.0 |
""",
)

# 6. Superseded 仍标记为 Implemented
test_case(
    "Superseded 仍标记为 Implemented",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 旧功能 | Superseded | `crates/old/src/lib.rs` | {COMMIT} | .github/workflows/ci.yml#quality | | v0.1.0 |
| 新功能 | Implemented | `crates/new/src/lib.rs` | {COMMIT} | .github/workflows/ci.yml#quality | | v0.1.0 |
""",
)

# 8. BogusStatus：非法英文状态应被拒绝
test_case(
    "BogusStatus 非法状态",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | BogusStatus | `crates/foo/src/lib.rs` | {COMMIT} | | | |
""",
)

# 未知中文状态不能因包含 CJK 字符而绕过校验。
test_case(
    "未知中文状态必须拒绝",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | 未知状态 | | | | | |
""",
)

# 仅允许显式登记的历史描述状态；这些状态不应被映射成 Implemented。
test_case(
    "显式允许的历史中文状态",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 历史功能 A | **未实现**（决策禁止） | | | | | |
| 历史功能 B | 部分：尚有实现缺口 | | | | | |
| 历史功能 C | 已有（历史实现记录） | | | | | |
| 历史功能 D | 不在仓库范围（集成方负责） | | | | | |
""",
    expect_fail=False,
)

# 9. Implemented 缺少 code_path
test_case(
    "Implemented 缺少 code_path",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | Implemented | | {COMMIT} | | | |
""",
)

# 10. Tested 缺少 test_path
test_case(
    "Tested 缺少 test_path",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某测试 | Tested | | {COMMIT} | .github/workflows/ci.yml#quality | | |
""",
)

# 11. Tested 行的测试路径必须相对**注入根目录**解析（ABE_REPO_ROOT）。
#     这里引用一个在真实仓库根目录下存在、但在注入根目录（临时目录）下不存在的文件：
#     若检查器回落到模块级 REPO_ROOT，这条路径会被误判为存在，负向用例就失效。
test_case(
    "Tested 测试路径必须相对注入根目录解析",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某测试 | Tested | `crates/abe-evidence/src/trust.rs` | {COMMIT} | .github/workflows/ci.yml#quality | | v0.1.0 |
""",
)

# 12. README 索引状态与 ADR 正文 §5 最高状态不一致 -> 必须拒绝。
#     索引声明 `Implemented`，正文最高状态是 `Proposed`。
with tempfile.TemporaryDirectory() as td:
    tmpdir = Path(td)
    commit = init_git_repo(tmpdir)
    code, output = run_checker_on(
        tmpdir,
        "ABE-ADR-999-test.md",
        """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | Proposed | — | — | — | — | — |
""".replace(COMMIT_PLACEHOLDER, commit),
        readme=(
            "# ADR 索引\n\n"
            "| ADR | 主题 | 生命周期状态 | 评审记录 |\n"
            "| --- | --- | --- | --- |\n"
            "| [ABE-ADR-999](ABE-ADR-999-test.md) | 测试主题 | `Implemented` | |\n"
        ),
    )
    if code != 0:
        print("  [PASS] README 索引与正文状态不一致: exit_code=%d" % code)
    else:
        FAILURES += 1
        print("  [FAIL] README 索引与正文状态不一致: 检查器不应通过: %s" % output[:300])

# 13. 伪造的 commit 哈希必须被拒绝（Issue #116）。
#     修复前这里只要字段非空就能通过：门禁从不问 git「这个提交存在吗」。
test_case(
    "伪造的 commit 必须被拒绝",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | Implemented | `crates/foo/src/lib.rs` | %s | .github/workflows/ci.yml#quality | | v0.1.0 |
""" % FABRICATED_COMMIT,
)

# 14. 不可核验的 CI 运行标识必须被拒绝。
test_case(
    "自由文本的 CI 运行标识必须被拒绝",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | Implemented | `crates/foo/src/lib.rs` | {COMMIT} | totally-not-a-run-id | | v0.1.0 |
""",
)

# 15. 仓库历史不可用时，门禁必须显式失败，不能静默通过。
test_case(
    "仓库历史不可用时必须失败",
    """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | Implemented | `crates/foo/src/lib.rs` | {COMMIT} | .github/workflows/ci.yml#quality | | v0.1.0 |
""",
    git_repo=False,
)

# 7. 正常情况：全部合法，应通过
with tempfile.TemporaryDirectory() as td:
    tmpdir = Path(td)
    commit = init_git_repo(tmpdir)
    code, output = run_checker_on(
        tmpdir,
        "ABE-ADR-999-test.md",
        """# ABE-ADR-999 测试

## 5. 实施状态（实测）

| 项 | 生命周期状态 | 代码路径/落点 | 提交哈希 | CI 运行 | 验证报告 | 发行版本 |
| --- | --- | --- | --- | --- | --- | --- |
| 某功能 | Implemented | `docs/adr/ABE-ADR-999-test.md` | %s | .github/workflows/ci.yml#quality | docs/audits/report.md | v0.1.0 |
""" % commit,
    )
    if code == 0:
        print("  [PASS] 正常情况：全部合法，检查器通过")
    else:
        FAILURES += 1
        print(f"  [FAIL] 正常情况：全部合法，检查器不应失败: {output[:300]}")

print()
if FAILURES:
    print(f"{FAILURES} 个负面测试失败")
    sys.exit(1)
else:
    print("所有负面测试通过")

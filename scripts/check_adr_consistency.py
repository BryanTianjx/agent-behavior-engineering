#!/usr/bin/env python3
"""ADR 一致性自动化门禁（Issue #15 / ABE-AUD-002）

对所有 ADR 文件执行以下校验，失败即退出非零码：

1. 状态合法性：§5 实施状态表中每行的状态字段必须属于八种合法状态。
2. 证据完备性：Implemented 行必须携带 code_path + commit；Tested 行必须携带
   test_path + ci_run；Verified 行必须携带 verification_report；Released 行必须
   携带 release。
3. 代码路径存在：Implemented 行声明的 code_path 必须在仓库中存在。
4. 测试路径存在：Tested 行声明的 test_path 必须在仓库中存在。
5. 被替代不可再当前：Superseded 状态的 ADR，其 §5 实施状态不得再出现
   Implemented/Tested/Verified/Released 行，且必须携带 superseded_by 字段。
6. 索引一致性：docs/adr/README.md 索引表中的状态列必须与各 ADR 正文 §5
   实施状态表中的最高状态一致。
7. 证据可核验（不再停留在"字段非空"）：
   - 引用的 commit 必须真实存在于仓库历史（`git cat-file -e <sha>^{commit}`），
     伪造的提交哈希不是证据；
   - 引用的 ci_run 必须是可核验的运行标识（workflow 引用 / run 链接 / run id），
     自由文本不是证据；
   - 仓库历史不可用时（例如浅克隆或非 git 目录），门禁**显式告警并失败**，
     绝不把"无法核验"当作通过；
   - 已知的历史缺口必须登记在例外表 scripts/adr-evidence-exceptions.json
     （scope/reason/owner/expiry 齐全且未过期），否则不予豁免。
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
# 允许通过环境变量覆盖基准目录（用于负面测试）
ENV_REPO_ROOT = Path(os.environ.get("ABE_REPO_ROOT", str(REPO_ROOT)))
ADR_DIR = ENV_REPO_ROOT / "docs" / "adr"
README_PATH = ADR_DIR / "README.md"

# 证据例外登记表：已知的历史缺口必须显式登记（scope/reason/owner/expiry），
# 否则门禁不予豁免。登记表属于门禁本身，因此固定在脚本目录，不随注入根目录漂移。
EXCEPTIONS_PATH = Path(
    os.environ.get(
        "ABE_ADR_EXCEPTIONS",
        str(Path(__file__).resolve().parent / "adr-evidence-exceptions.json"),
    )
)

# git 调用超时（秒）：证据核验不能无限期挂起。
GIT_TIMEOUT = 30

# 表格中表示"无"的占位符：这些值不构成证据引用，不做核验。
PLACEHOLDER_VALUES = {"", "-", "--", "---", "—", "–", "n/a", "N/A"}

# 合法的提交哈希形态（7–40 位十六进制，git 的缩写与全长）。
COMMIT_REFERENCE_PATTERN = re.compile(r"^[0-9a-fA-F]{7,40}$")

# 合法的 CI 运行标识形态：
# - workflow 引用：.github/workflows/ci.yml#quality
# - 运行链接：https://github.com/<owner>/<repo>/actions/runs/<run id>
# - 纯 run id：#1234567890
CI_RUN_REFERENCE_PATTERNS = (
    re.compile(r"^\.github/workflows/[A-Za-z0-9._-]+\.ya?ml(#[A-Za-z0-9._-]+)?$"),
    re.compile(r"^https://github\.com/[A-Za-z0-9._-]+/[A-Za-z0-9._-]+/actions/runs/\d+$"),
    re.compile(r"^#?\d{5,}$"),
)

VALID_STATUSES = {
    "Proposed", "Under Review", "Accepted", "Implemented",
    "Tested", "Verified", "Released", "Superseded",
}

# 状态 -> 必须携带的证据字段
REQUIRED_EVIDENCE = {
    "Implemented": ["commit", "code_path"],
    "Tested": ["ci_run", "test_path"],
    "Verified": ["verification_report"],
    "Released": ["release"],
}

# 各字段在表格中的列索引（0-based，相对于表头行）
COL_ITEM = 0
COL_STATUS = 1
COL_LANDING = 2
COL_COMMIT = 3
COL_CI = 4
COL_VERIFY = 5
COL_RELEASE = 6

# 字段 -> 表格列索引（用于 REQUIRED_EVIDENCE 字段校验）
EVIDENCE_COL = {
    "commit": COL_COMMIT,
    "ci_run": COL_CI,
    "verification_report": COL_VERIFY,
    "release": COL_RELEASE,
    "code_path": COL_LANDING,
    "test_path": COL_LANDING,
}

# 生命周期状态的显式顺序，用于计算各 ADR 的最高实施状态（不依赖扫描顺序）。
LIFECYCLE_ORDER = (
    "Proposed", "Under Review", "Accepted", "Implemented",
    "Tested", "Verified", "Released", "Superseded",
)
_ORDER_INDEX = {s: n for n, s in enumerate(LIFECYCLE_ORDER)}

# Explicit legacy labels retained in older ADR status tables. These are
# descriptive non-lifecycle states: they do not contribute to the index rank
# and must never be inferred from arbitrary Chinese text.
LEGACY_STATUS_LABELS = (
    "不在仓库范围", "不在范围", "未实现", "不采纳", "部分", "已有",
)


def parse_lifecycle_status(raw_status: str) -> tuple[str, bool]:
    """Return (canonical lifecycle status, valid); legacy labels have no rank."""
    status = raw_status.replace("**", "").replace("`", "").strip()
    suffix_boundaries = (" ", "（", "(", ":", "：")
    for candidate in sorted(VALID_STATUSES, key=len, reverse=True):
        if status == candidate or any(status.startswith(candidate + b) for b in suffix_boundaries):
            return candidate, True
    for legacy in LEGACY_STATUS_LABELS:
        if status == legacy or any(status.startswith(legacy + b) for b in suffix_boundaries):
            return "", True
    return "", not status



def fail(msg: str) -> None:
    print(f"::error::{msg}")
    sys.exit(1)


# ---------------------------------------------------------------------------
# 证据核验：commit 存在性 + ci_run 形态 + 例外登记表
#
# 「字段非空」不是证据：伪造的提交哈希和自由文本的运行标识曾经可以直接通过
# 本门禁。这里把证据引用变成可核验的引用，并且核验不了时显式失败。
# ---------------------------------------------------------------------------

_GIT_REPO_CACHE: dict[str, bool] = {}
_COMMIT_CACHE: dict[tuple[str, str], bool | None] = {}


def git_repository_available(root: Path) -> bool:
    """仓库历史是否可以从 `root` 访问。"""
    key = str(root)
    if key not in _GIT_REPO_CACHE:
        try:
            proc = subprocess.run(
                ["git", "-C", str(root), "rev-parse", "--git-dir"],
                capture_output=True,
                text=True,
                timeout=GIT_TIMEOUT,
            )
            _GIT_REPO_CACHE[key] = proc.returncode == 0
        except (OSError, subprocess.SubprocessError):
            _GIT_REPO_CACHE[key] = False
    return _GIT_REPO_CACHE[key]


def commit_exists(root: Path, sha: str) -> bool | None:
    """`sha` 是否是仓库中真实存在的提交。

    返回 `None` 表示**无法核验**（仓库历史不可用：非 git 目录、浅克隆缺少该
    提交对象、git 不可用）。调用方必须把 `None` 当作失败处理——「无法核验」
    绝不能被读成通过。
    """
    key = (str(root), sha)
    if key in _COMMIT_CACHE:
        return _COMMIT_CACHE[key]
    result: bool | None
    if not git_repository_available(root):
        result = None
    else:
        try:
            proc = subprocess.run(
                ["git", "-C", str(root), "cat-file", "-e", f"{sha}^{{commit}}"],
                capture_output=True,
                text=True,
                timeout=GIT_TIMEOUT,
            )
            result = proc.returncode == 0
        except (OSError, subprocess.SubprocessError):
            result = None
    _COMMIT_CACHE[key] = result
    return result


def validate_evidence_exception(entry: object, index: int) -> list[str]:
    """例外必须写明 scope / reason / owner / 未过期的 expiry，缺一不可。"""
    errors: list[str] = []
    if not isinstance(entry, dict):
        return [f"证据例外[{index}] 必须是对象"]
    for field in ("scope", "reason", "owner", "expiry"):
        if not entry.get(field):
            errors.append(f"证据例外[{index}] 缺少必填字段：{field}")
    expiry = entry.get("expiry")
    if expiry:
        try:
            exp = datetime.fromisoformat(str(expiry).replace("Z", "+00:00"))
            if exp.tzinfo is None:
                exp = exp.replace(tzinfo=timezone.utc)
            if exp <= datetime.now(timezone.utc):
                errors.append(f"证据例外[{index}] expiry 必须晚于当前时间：{expiry}")
        except ValueError:
            errors.append(f"证据例外[{index}] expiry 不是合法日期：{expiry}")
    return errors


def load_evidence_exceptions(path: Path) -> tuple[list[dict], list[str]]:
    """加载证据例外登记表，返回 (有效例外, 登记表自身的问题)。"""
    if not path.exists():
        return [], [f"ADR 证据例外登记表不存在：{path}"]
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        return [], [f"ADR 证据例外登记表不是合法 JSON：{path} ({exc})"]
    if not isinstance(data, list):
        return [], [f"ADR 证据例外登记表必须是 JSON 数组：{path}"]
    valid: list[dict] = []
    problems: list[str] = []
    for index, entry in enumerate(data):
        entry_errors = validate_evidence_exception(entry, index)
        if entry_errors:
            problems.extend(entry_errors)
        elif isinstance(entry, dict):
            valid.append(entry)
    return valid, problems


def exception_covers(exceptions: list[dict], scope: str) -> dict | None:
    """返回覆盖该 scope 的有效例外（没有则 None）。"""
    for entry in exceptions:
        if str(entry.get("scope", "")) == scope:
            return entry
    return None


def check_commit_reference(
    path: Path,
    row: int,
    item: str,
    sha: str,
    exceptions: list[dict],
    waivers: dict[tuple[str, str], int],
) -> list[str]:
    """核验引用的 commit：必须是仓库历史中真实存在的提交。"""
    errors: list[str] = []
    if not COMMIT_REFERENCE_PATTERN.match(sha):
        return [
            f"{path} §5 第 {row} 行（{item}）：commit {sha!r} 不是合法的提交哈希，证据无效"
        ]
    scope = f"commit:{sha}"
    exception = exception_covers(exceptions, scope)
    if exception is not None:
        key = (str(path), scope)
        waivers[key] = waivers.get(key, 0) + 1
        return errors
    exists = commit_exists(ENV_REPO_ROOT, sha)
    if exists is None:
        return [
            f"{path} §5 第 {row} 行（{item}）：无法核验 commit {sha}"
            f"（仓库历史不可用：git 无法在 {ENV_REPO_ROOT} 解析该提交）——"
            "证据不可核验，门禁不得通过"
        ]
    if not exists:
        return [
            f"{path} §5 第 {row} 行（{item}）：commit {sha} 在仓库历史中不存在，证据无效"
        ]
    return errors


def check_ci_run_reference(
    path: Path,
    row: int,
    item: str,
    value: str,
    exceptions: list[dict],
    waivers: dict[tuple[str, str], int],
) -> list[str]:
    """核验引用的 ci_run：必须是可核验的运行标识（而不是自由文本）。"""
    if any(pattern.match(value) for pattern in CI_RUN_REFERENCE_PATTERNS):
        return []
    scope = f"ci_run:{value}"
    exception = exception_covers(exceptions, scope)
    if exception is not None:
        key = (str(path), scope)
        waivers[key] = waivers.get(key, 0) + 1
        return []
    return [
        f"{path} §5 第 {row} 行（{item}）：CI 运行标识 {value!r} 不是可核验的运行引用"
        "（必须是 workflow 引用、运行链接或 run id）"
    ]


def parse_table_rows(md_text: str, header_pattern: str) -> list[list[str]]:
    """从 Markdown 文本中提取给定表头后的数据行。

    header_pattern 是表头的第一列内容，用于定位正确的表格。
    返回每一行的单元格列表（已 strip）。
    """
    lines = md_text.split("\n")
    rows: list[list[str]] = []
    capture = False
    for line in lines:
        stripped = line.strip()
        if not stripped.startswith("|"):
            capture = False
            continue
        cells = [c.strip() for c in stripped.split("|")]
        # cells[0] 和 cells[-1] 通常是空字符串（首尾的 |）
        if cells[1:-1] and cells[1] == header_pattern.split("|")[0].strip():
            capture = True
            continue  # 跳过表头
        if capture:
            if not any(c for c in cells[1:-1]):
                continue  # 分隔符行或空行
            rows.append(cells[1:-1])
    return rows


def find_section5_table(md_text: str) -> str | None:
    """查找 §5 实施状态表格的原始文本块。"""
    lines = md_text.split("\n")
    in_section5 = False
    table_lines: list[str] = []
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("## 5") or stripped == "## 实施状态":
            in_section5 = True
            continue
        if in_section5:
            if stripped.startswith("## ") and stripped not in ("## 5", "## 实施状态"):
                break
            table_lines.append(line)
    return "\n".join(table_lines) if table_lines else None


def check_adr_file(
    path: Path,
    exceptions: list[dict],
    waivers: dict[tuple[str, str], int],
) -> tuple[list[str], str]:
    """检查单个 ADR 文件，返回错误信息列表。

    `exceptions` 是证据例外登记表中的有效例外，`waivers` 收集「已豁免但
    仍需人工处理」的可见告警（按 文件 + scope 聚合）。
    """
    errors: list[str] = []
    text = path.read_text(encoding="utf-8")
    section5 = find_section5_table(text)
    if section5 is None:
        errors.append(f"{path}: 未找到 §5 实施状态表")
        return errors, ""

    lines = section5.split("\n")
    data_rows: list[list[str]] = []
    in_table = False
    for line in lines:
        stripped = line.strip()
        if not stripped.startswith("|"):
            in_table = False
            continue
        cells = [c.strip() for c in stripped.split("|")]
        if len(cells) < 3:
            continue
        # 识别表头行：第三列是 "生命周期状态" 或 "状态"（第二列是 "项"）
        if len(cells) >= 3 and cells[2] in ("生命周期状态", "状态"):
            in_table = True
            continue
        if in_table:
            # 分隔符行：全是 ---
            if all(set(c) <= {"-", ":", " "} for c in cells[1:-1] if c):
                continue
            data_rows.append(cells[1:-1])

    highest_status = ""
    _highest_rank = -1
    for i, cells in enumerate(data_rows):
        if len(cells) < COL_STATUS + 1:
            errors.append(f"{path} §5 第 {i+1} 行：列数不足（状态列缺失）")
            continue

        item = cells[COL_ITEM]
        status = cells[COL_STATUS]

        # Status validity is explicit and fail-closed. Legacy descriptive labels
        # are allowlisted above; arbitrary CJK text is not a valid status.
        pure_status, status_is_valid = parse_lifecycle_status(status)
        if not status_is_valid:
            errors.append(
                f"{path} §5 第 {i+1} 行（{item}）：非法状态 '{status}'"
            )
            continue

        if pure_status and _ORDER_INDEX.get(pure_status, -1) > _highest_rank:
            highest_status = pure_status
            _highest_rank = _ORDER_INDEX[pure_status]

        # 2. 证据完备性：只有精确状态才检查
        if pure_status in REQUIRED_EVIDENCE:
            for field in REQUIRED_EVIDENCE[pure_status]:
                col = EVIDENCE_COL[field]
                if col >= len(cells) or not cells[col] or cells[col] in ("—", "-"):
                    errors.append(
                        f"{path} §5 第 {i+1} 行（{item}，状态={status}）：缺少证据字段 {field}"
                    )

        # 2b. 证据可核验：引用的 commit 必须真实存在，ci_run 必须是可核验的运行标识
        if pure_status:
            if COL_COMMIT < len(cells):
                commit_value = cells[COL_COMMIT].strip()
                if commit_value and commit_value not in PLACEHOLDER_VALUES:
                    errors.extend(
                        check_commit_reference(
                            path, i + 1, item, commit_value, exceptions, waivers
                        )
                    )
            if COL_CI < len(cells):
                ci_value = cells[COL_CI].strip()
                if ci_value and ci_value not in PLACEHOLDER_VALUES:
                    errors.extend(
                        check_ci_run_reference(
                            path, i + 1, item, ci_value, exceptions, waivers
                        )
                    )

        # 3. 代码路径存在（Implemented）：只检查看起来像文件路径的反引号内容
        if pure_status == "Implemented" and COL_LANDING < len(cells):
            landing = cells[COL_LANDING]
            if landing and landing not in ("—", "-"):
                paths = re.findall(r"`([^`]+)`", landing)
                for p in paths:
                    p = p.split(":")[0]
                    for sub in p.split("、`"):
                        sub = sub.strip()
                        if not sub:
                            continue
                        # 跳过通配符、glob 模式、API 路径（以 / 开头）
                        if any(c in sub for c in ("*", "{", "}")):
                            continue
                        if sub.startswith("/"):
                            continue
                        # 只检查看起来像文件路径的内容（含 / 或 文件扩展名）
                        if "/" not in sub and not any(
                            sub.endswith(ext) for ext in (".rs", ".md", ".json", ".toml", ".yaml", ".yml")
                        ):
                            continue
                        # 尝试多个基准路径（相对仓库根、crates/ 等；受 ABE_REPO_ROOT 注入根目录控制）
                        candidates = [ENV_REPO_ROOT / sub]
                        if not sub.startswith("crates/") and "/" not in sub:
                            candidates.append(ENV_REPO_ROOT / "crates" / sub)
                        # 不明确的相对路径（如 diagram.rs、main.rs）不报错，避免误报
                        if not any(c.exists() for c in candidates) and "/" not in sub:
                            continue
                        if not any(c.exists() for c in candidates):
                            errors.append(
                                f"{path} §5 第 {i+1} 行（{item}）：代码路径不存在 {sub}"
                            )

        # 4. 测试路径存在（Tested）
        if pure_status == "Tested" and COL_LANDING < len(cells):
            landing = cells[COL_LANDING]
            if landing and landing not in ("—", "-"):
                paths = re.findall(r"`([^`]+)`", landing)
                for p in paths:
                    p = p.split(":")[0]
                    for sub in p.split("、`"):
                        sub = sub.strip()
                        if not sub:
                            continue
                        if any(c in sub for c in ("*", "{", "}")):
                            continue
                        if sub.startswith("/"):
                            continue
                        if "/" not in sub and not any(
                            sub.endswith(ext) for ext in (".rs", ".md", ".json", ".toml", ".yaml", ".yml")
                        ):
                            continue
                        # 与 Implemented 分支一致：受 ABE_REPO_ROOT 注入根目录控制，
                        # 不得回落到模块级 REPO_ROOT（否则注入根目录下的路径永远解析成功）。
                        candidates = [ENV_REPO_ROOT / sub]
                        if not sub.startswith("crates/") and "/" not in sub:
                            candidates.append(ENV_REPO_ROOT / "crates" / sub)
                        if not any(c.exists() for c in candidates):
                            errors.append(
                                f"{path} §5 第 {i+1} 行（{item}）：测试路径不存在 {sub}"
                            )

    # 5. Superseded 不得再有 Implemented/Tested/Verified/Released
    for i, cells in enumerate(data_rows):
        if len(cells) < COL_STATUS + 1:
            continue
        status_i = cells[COL_STATUS]
        pure_i, _ = parse_lifecycle_status(status_i)
        if pure_i != "Superseded":
            continue
        for j, other in enumerate(data_rows):
            if j == i:
                continue
            status_j = other[COL_STATUS]
            pure_j, _ = parse_lifecycle_status(status_j)
            if pure_j in ("Implemented", "Tested", "Verified", "Released"):
                errors.append(
                    f"{path} §5：Superseded 行（第 {i+1} 行）与活跃状态行（第 {j+1} 行，状态={status_j}）共存，Superseded ADR 不得再标记当前状态"
                )

    return errors, highest_status


def check_index_consistency(exceptions: list[dict]) -> list[str]:
    """检查 README 索引表与各 ADR 正文 §5 表的最高状态一致性。"""
    errors: list[str] = []
    readme = README_PATH.read_text(encoding="utf-8")

    # 解析 README 索引表
    index_rows: dict[str, str] = {}  # adr_name -> 索引中的状态
    lines = readme.split("\n")
    in_index = False
    for line in lines:
        stripped = line.strip()
        if not stripped.startswith("|"):
            in_index = False
            continue
        cells = [c.strip() for c in stripped.split("|")]
        if len(cells) < 4:
            continue
        # 识别索引表头：| ADR | 主题 | 生命周期状态 | ...
        if len(cells) >= 4 and cells[1] == "ADR" and "状态" in cells[3]:
            in_index = True
            continue
        if in_index:
            if all(set(c) <= {"-", ":", " "} for c in cells[1:-1] if c):
                continue
            # cells[1] 是 ADR 链接如 [ABE-ADR-001](xxx.md)
            link = cells[1]
            match = re.search(r"\[(ABE-ADR-\d+)\]\((\S+\.md)\)", link)
            if match:
                adr_name = match.group(1)
                adr_file = match.group(2)
                status = cells[3] if len(cells) > 3 else ""
                index_rows[adr_file] = status

    # 与各 ADR 正文比对
    for adr_file, index_status in index_rows.items():
        path = ADR_DIR / adr_file
        if not path.exists():
            errors.append(f"README 索引引用不存在的文件：{adr_file}")
            continue
        _errors, highest_status = check_adr_file(path, exceptions, {})
        errors.extend(_errors)
        if highest_status and index_status:
            # 提取反引号中的状态
            idx_status_clean = re.sub(r"[`\s]", "", index_status)
            highest_clean = re.sub(r"[`\s]", "", highest_status)
            if idx_status_clean != highest_clean:
                errors.append(
                    f"README 索引 {adr_file} 状态={index_status} 与正文最高状态={highest_status} 不一致"
                )

    return errors


def main() -> None:
    all_errors: list[str] = []
    waivers: dict[tuple[str, str], int] = {}

    # 证据例外登记表：缺失或不完整即失败（fail closed）
    exceptions, exception_problems = load_evidence_exceptions(EXCEPTIONS_PATH)
    all_errors.extend(exception_problems)

    # 检查所有 ADR 文件
    adr_files = sorted(ADR_DIR.glob("ABE-ADR-*.md"))
    for path in adr_files:
        errors, _ = check_adr_file(path, exceptions, waivers)
        all_errors.extend(errors)

    # 检查索引一致性
    all_errors.extend(check_index_consistency(exceptions))

    # 去重：同一个 ADR 文件会被主流程与索引一致性流程各检查一次。
    all_errors = list(dict.fromkeys(all_errors))

    if all_errors:
        for e in all_errors:
            print(f"::error::{e}")
        print(f"\n{len(all_errors)} 个 ADR 一致性检查失败")
        sys.exit(1)

    # 例外必须显式可见：一份「有豁免的通过」不能被读成干净通过。
    if waivers:
        total = sum(waivers.values())
        for (file_path, scope), count in sorted(waivers.items()):
            exception = exception_covers(exceptions, scope) or {}
            print(
                f"::warning::{file_path}：{count} 行证据引用 {scope} 无法核验"
                f"（不在仓库历史中 / 不可核验），由已登记例外豁免"
                f"（owner={exception.get('owner')}，expiry={exception.get('expiry')}）"
                f"——这些行尚未绑定到真实证据"
            )
        print(
            f"\n注意：{total} 条证据引用依赖已登记的例外"
            f"（登记表：{EXCEPTIONS_PATH}），到期后必须重新核验或修正证据。"
        )
    print(f"ADR 一致性检查通过：{len(adr_files)} 个 ADR 文件均符合规范")


if __name__ == "__main__":
    main()

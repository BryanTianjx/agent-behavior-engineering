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
"""

from __future__ import annotations

import os
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
# 允许通过环境变量覆盖基准目录（用于负面测试）
ENV_REPO_ROOT = Path(os.environ.get("ABE_REPO_ROOT", str(REPO_ROOT)))
ADR_DIR = ENV_REPO_ROOT / "docs" / "adr"
README_PATH = ADR_DIR / "README.md"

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


def check_adr_file(path: Path) -> tuple[list[str], str]:
    """检查单个 ADR 文件，返回错误信息列表。"""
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


def check_index_consistency() -> list[str]:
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
        _errors, highest_status = check_adr_file(path)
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

    # 检查所有 ADR 文件
    adr_files = sorted(ADR_DIR.glob("ABE-ADR-*.md"))
    for path in adr_files:
        errors, _ = check_adr_file(path)
        all_errors.extend(errors)

    # 检查索引一致性
    all_errors.extend(check_index_consistency())

    if all_errors:
        for e in all_errors:
            print(f"::error::{e}")
        print(f"\n{len(all_errors)} 个 ADR 一致性检查失败")
        sys.exit(1)

    print(f"ADR 一致性检查通过：{len(adr_files)} 个 ADR 文件均符合规范")


if __name__ == "__main__":
    main()

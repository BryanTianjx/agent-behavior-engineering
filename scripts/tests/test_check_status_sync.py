#!/usr/bin/env python3
"""Unit tests for scripts/check_status_sync.py (ABE-DOC-001).

The remediation tracker is the single source of truth for task status, but
three other documents restate that status for readers who do not open it.
Those restatements had drifted (the plan claimed "0 TESTED" for two packages
that had four and three tested tasks; the closure report still claimed an
entire work package was unimplemented). A status table that lies about the
work is evidence, and the release decision reads it.

The gate must therefore fail closed on any disagreement, and the test suite
must prove it rejects a broken document rather than merely accepting a good
one — including the subtle case where a document mentions a task id in prose
and must NOT be mistaken for a machine-readable status cell.

Run with either:
    python3 scripts/tests/test_check_status_sync.py
    python3 -m unittest discover -s scripts/tests -v
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "check_status_sync.py"

TRACKER = """## 2. 工作包进度

| 工作包 | 任务数 | OPEN | IN_PROGRESS | IMPLEMENTED | TESTED | VERIFIED | CLOSED |
| --- | --- | --- | --- | --- | --- | --- | --- |
| P0 包 | 2 | 1 | 0 | 0 | 1 | 0 | 0 |
| P1 包 | 1 | 0 | 0 | 1 | 0 | 0 | 0 |
| **合计（3）** | **3** | **1** | **0** | **1** | **1** | **0** | **0** |

## 3. 任务状态表

### 3.1 P0 · 包

| ID | 任务 | 依赖 | 状态 | 证据 | 独立复核 | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-TD-001 | 任务一 | — | `TESTED` | e | — | n |
| ABE-TD-002 | 任务二 | — | `OPEN` | — | — | n |

### 3.2 P1 · 包

| ID | 任务 | 依赖 | 状态 | 证据 | 独立复核 | 备注 |
| --- | --- | --- | --- | --- | --- | --- |
| ABE-TD-003 | 任务三 | — | `IMPLEMENTED` | e | — | n |
"""

PENDING = """## 2. 总览

|| 阶段 | 任务数 | OPEN | IN_PROGRESS | IMPLEMENTED | TESTED | VERIFIED | CLOSED | 完成度 ||
||---|---|---|---|---|---|---|---|---|
|| P0 包 | 2 (TD-001~002) | 1 | 0 | 0 | 1 | 0 | 0 | 50% ||
|| P1 包 | 1 (TD-003) | 0 | 0 | 1 | 0 | 0 | 0 | 0% ||
|| **合计（3）** | **3** | **1** | **0** | **1** | **1** | **0** | **0** | ~33% ||

## 3. 未完成任务详情

| ID | 任务 | 来源 | 风险 | 依赖 | 状态 | 所需证据 | 验收条件 |
|---|---|---|---|---|---|---|---|
| TD-001 | 任务一 | f | P0 | — | TESTED | e | a |
| TD-002 | 任务二 | f | P0 | TD-001 | OPEN | e | a |
| TD-003 | 任务三 | f | P1 | — | IMPLEMENTED | e | a |

## 4. G 验收项状态

| 验收项 | 完成条件 | 当前判定 | Tracker §3 状态 | 仍缺 |
|---|---|---|---|---|
| G1 第一项 | c | NOT ASSESSED | TD-001~002: 1 TESTED, 1 OPEN | x |
| G2 第二项 | c | NOT ASSESSED | TD-003: 1 IMPLEMENTED | x |
"""

CLOSURE = """## 2.1 实施进度快照

| 验收项 | Tracker §3 状态 | 进度 | 仍缺 |
|---|---|---|---|
| G1 第一项 | TD-001~002: 1 TESTED, 1 OPEN | p | x |
| G2 第二项 | TD-003: 1 IMPLEMENTED | p | x |

## 3. 任务级汇总

| 状态 | 数量 | 说明 |
| --- | --- | --- |
| `CLOSED` | 0 / 3 | n |
| `VERIFIED` | 0 / 3 | n |
| `TESTED` | 1 / 3 | n |
| `IMPLEMENTED` | 1 / 3 | n |
| `IN_PROGRESS` | 0 / 3 | n |
| `OPEN` | 1 / 3 | n |
"""


def run_gate(tracker: Path, pending: Path, closure: Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        [
            sys.executable,
            str(SCRIPT),
            "--tracker",
            str(tracker),
            "--pending",
            str(pending),
            "--closure",
            str(closure),
        ],
        capture_output=True,
        text=True,
        timeout=60,
    )


class StatusSyncGateTests(unittest.TestCase):
    """The gate accepts consistent documents and rejects every broken variant."""

    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.tracker = self.root / "tracker.md"
        self.pending = self.root / "pending.md"
        self.closure = self.root / "closure.md"
        self.tracker.write_text(TRACKER, encoding="utf-8")
        self.pending.write_text(PENDING, encoding="utf-8")
        self.closure.write_text(CLOSURE, encoding="utf-8")

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def gate(self) -> subprocess.CompletedProcess:
        return run_gate(self.tracker, self.pending, self.closure)

    # ---------------------------------------------------------------- happy

    def test_consistent_documents_pass(self) -> None:
        result = self.gate()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("STATUS-SYNC PASS", result.stdout)

    # ------------------------------------------------- plan §2 (summary)

    def test_pending_summary_count_mismatch_fails(self) -> None:
        text = self.pending.read_text(encoding="utf-8").replace(
            "|| P0 包 | 2 (TD-001~002) | 1 | 0 | 0 | 1 | 0 | 0 | 50% ||",
            "|| P0 包 | 2 (TD-001~002) | 1 | 0 | 0 | 5 | 0 | 0 | 50% ||",
        )
        self.pending.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("says TESTED=5", result.stderr)

    def test_pending_summary_missing_package_row_fails(self) -> None:
        text = self.pending.read_text(encoding="utf-8")
        text = "\n".join(
            line for line in text.splitlines() if not line.startswith("|| P1 包")
        )
        self.pending.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("no completion row for package P1", result.stderr)

    # -------------------------------------------------- plan §3 (per task)

    def test_pending_task_status_mismatch_fails(self) -> None:
        text = self.pending.read_text(encoding="utf-8").replace(
            "| TD-002 | 任务二 | f | P0 | TD-001 | OPEN | e | a |",
            "| TD-002 | 任务二 | f | P0 | TD-001 | TESTED | e | a |",
        )
        self.pending.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("says TESTED, but the tracker says OPEN", result.stderr)

    def test_pending_task_unknown_id_fails(self) -> None:
        text = self.pending.read_text(encoding="utf-8").replace(
            "| TD-003 | 任务三 | f | P1 | — | IMPLEMENTED | e | a |",
            "| TD-999 | 任务三 | f | P1 | — | IMPLEMENTED | e | a |",
        )
        self.pending.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("not a task in the tracker", result.stderr)

    # ------------------------------------------- acceptance-item status cells

    def test_pending_g_status_cell_mismatch_fails(self) -> None:
        text = self.pending.read_text(encoding="utf-8").replace(
            "TD-001~002: 1 TESTED, 1 OPEN",
            "TD-001~002: 2 TESTED",
        )
        self.pending.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("says 2 TESTED", result.stderr)

    def test_pending_g_status_cell_missing_fails(self) -> None:
        text = self.pending.read_text(encoding="utf-8").replace(
            "| G1 第一项 | c | NOT ASSESSED | TD-001~002: 1 TESTED, 1 OPEN | x |",
            "| G1 第一项 | c | NOT ASSESSED | 尚无 | x |",
        )
        self.pending.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("no machine-readable status cell", result.stderr)

    def test_prose_task_id_is_not_a_status_cell(self) -> None:
        """A prose mention of a task id must never be read as a status cell."""
        text = self.pending.read_text(encoding="utf-8").replace(
            "| G1 第一项 | c | NOT ASSESSED | TD-001~002: 1 TESTED, 1 OPEN | x |",
            "| G1 第一项 | c | NOT ASSESSED | TD-001~002 全部未实施 | x |",
        )
        self.pending.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("no machine-readable status cell", result.stderr)

    def test_duplicate_status_cells_fail(self) -> None:
        text = self.pending.read_text(encoding="utf-8").replace(
            "| G1 第一项 | c | NOT ASSESSED | TD-001~002: 1 TESTED, 1 OPEN | x |",
            "| G1 第一项 | c | NOT ASSESSED | TD-001~002: 1 TESTED, 1 OPEN "
            "| TD-003: 1 IMPLEMENTED | x |",
        )
        self.pending.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("status cells", result.stderr)

    def test_status_cell_naming_unknown_task_fails(self) -> None:
        text = self.pending.read_text(encoding="utf-8").replace(
            "TD-003: 1 IMPLEMENTED",
            "TD-999: 1 IMPLEMENTED",
        )
        self.pending.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("not a task in the tracker", result.stderr)

    # ------------------------------------------------------- closure report

    def test_closure_status_cell_mismatch_fails(self) -> None:
        text = self.closure.read_text(encoding="utf-8").replace(
            "TD-003: 1 IMPLEMENTED",
            "TD-003: 1 TESTED",
        )
        self.closure.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("closure.md §2.1", result.stderr)

    def test_closure_status_cell_missing_fails(self) -> None:
        text = self.closure.read_text(encoding="utf-8").replace(
            "| G2 第二项 | TD-003: 1 IMPLEMENTED | p | x |",
            "| G2 第二项 | 尚未实施 | p | x |",
        )
        self.closure.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("no machine-readable status cell", result.stderr)

    # --------------------------------------------- closure report §3 summary

    def test_closure_summary_count_mismatch_fails(self) -> None:
        text = self.closure.read_text(encoding="utf-8").replace(
            "| `TESTED` | 1 / 3 | n |",
            "| `TESTED` | 9 / 3 | n |",
        )
        self.closure.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("says TESTED=9", result.stderr)

    def test_closure_summary_total_mismatch_fails(self) -> None:
        text = self.closure.read_text(encoding="utf-8").replace(
            "| `OPEN` | 1 / 3 | n |",
            "| `OPEN` | 1 / 28 | n |",
        )
        self.closure.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("task total is 28", result.stderr)

    def test_closure_summary_missing_status_row_fails(self) -> None:
        text = self.closure.read_text(encoding="utf-8")
        text = "\n".join(
            line for line in text.splitlines() if not line.startswith("| `CLOSED`")
        )
        self.closure.write_text(text, encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("no summary row for CLOSED", result.stderr)

    # --------------------------------------------------------- broken input

    def test_tracker_without_task_rows_fails(self) -> None:
        self.tracker.write_text("## 2. 工作包进度\n", encoding="utf-8")
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("no task rows", result.stderr)

    def test_missing_document_fails_closed(self) -> None:
        self.closure.unlink()
        result = self.gate()
        self.assertEqual(result.returncode, 1)
        self.assertIn("STATUS-SYNC FAIL", result.stderr)


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""Unit tests for scripts/check_remediation_tracker.py (ABE-AUD-007 ABE-N10).

The remediation tracker carries its status twice — once in the §2 work package
summary and once in the §3 task table.  The two copies drifted apart more than
once (the audit found the summary disagreeing with the task table; a later
correction re-introduced an off-by-one).  The gate must therefore fail closed
on any disagreement, and the test suite must prove it rejects a broken tracker
rather than merely accepting a good one.

Run with either:
    python3 scripts/tests/test_check_remediation_tracker.py
    python3 -m unittest discover -s scripts/tests -v
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "check_remediation_tracker.py"

TRACKER_TEMPLATE = """---
文档类型：整改状态跟踪表
---

# TRACKER

## 2. 工作包进度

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


def run_gate(tracker: Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, str(SCRIPT), "--tracker", str(tracker)],
        capture_output=True,
        text=True,
        timeout=60,
    )


class RemediationTrackerGateTests(unittest.TestCase):
    """The gate accepts a consistent tracker and rejects every broken variant."""

    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self._tmp.name)
        self.tracker = self.dir / "tracker.md"
        self.tracker.write_text(TRACKER_TEMPLATE, encoding="utf-8")

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def test_consistent_tracker_passes(self) -> None:
        proc = run_gate(self.tracker)

        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("TRACKER PASS", proc.stdout)
        self.assertIn("3 task rows", proc.stdout)

    def test_package_count_mismatch_fails(self) -> None:
        text = self.tracker.read_text(encoding="utf-8")
        text = text.replace("| P0 包 | 2 | 1 |", "| P0 包 | 3 | 1 |")
        self.tracker.write_text(text, encoding="utf-8")

        proc = run_gate(self.tracker)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("says 3 tasks", proc.stderr)

    def test_status_count_mismatch_fails(self) -> None:
        text = self.tracker.read_text(encoding="utf-8")
        text = text.replace("| P0 包 | 2 | 1 | 0 | 0 | 1 |", "| P0 包 | 2 | 0 | 0 | 0 | 2 |")
        self.tracker.write_text(text, encoding="utf-8")

        proc = run_gate(self.tracker)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("summary says OPEN=0", proc.stderr)
        self.assertIn("summary says TESTED=2", proc.stderr)

    def test_total_row_mismatch_fails(self) -> None:
        text = self.tracker.read_text(encoding="utf-8")
        text = text.replace(
            "| **合计（3）** | **3** | **1** |", "| **合计（3）** | **3** | **2** |"
        )
        self.tracker.write_text(text, encoding="utf-8")

        proc = run_gate(self.tracker)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("total row says OPEN=2", proc.stderr)

    def test_total_task_count_mismatch_fails(self) -> None:
        text = self.tracker.read_text(encoding="utf-8")
        text = text.replace("| **合计（3）** | **3** |", "| **合计（4）** | **4** |")
        self.tracker.write_text(text, encoding="utf-8")

        proc = run_gate(self.tracker)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("total row declares 4 tasks", proc.stderr)

    def test_unknown_status_fails(self) -> None:
        text = self.tracker.read_text(encoding="utf-8")
        text = text.replace(
            "| ABE-TD-002 | 任务二 | — | `OPEN` |", "| ABE-TD-002 | 任务二 | — | `DONE` |"
        )
        self.tracker.write_text(text, encoding="utf-8")

        proc = run_gate(self.tracker)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("unknown status", proc.stderr)

    def test_missing_task_id_fails(self) -> None:
        """A row with an empty ID cell shifts every column and must be caught."""
        text = self.tracker.read_text(encoding="utf-8")
        text = text.replace(
            "| ABE-TD-002 | 任务二 | — | `OPEN` |", "|| ABE-TD-002 | 任务二 | — | `OPEN` |"
        )
        self.tracker.write_text(text, encoding="utf-8")

        proc = run_gate(self.tracker)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("task rows", proc.stderr)

    def test_missing_tracker_fails(self) -> None:
        proc = run_gate(self.dir / "does-not-exist.md")

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("cannot read", proc.stderr)


class RepositoryTrackerTests(unittest.TestCase):
    """The tracker shipped in this repository must satisfy its own gate."""

    def test_repository_tracker_is_consistent(self) -> None:
        repo = Path(__file__).resolve().parent.parent.parent
        tracker = repo / "docs" / "assurance" / "remediation" / "ABE-REMEDIATION-TRACKER-R1.md"

        proc = run_gate(tracker)

        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("TRACKER PASS", proc.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)

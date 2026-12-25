#!/usr/bin/env python3
"""Unit tests for scripts/check_assurance_register.py (ABE-AUD-005 governance).

The assurance gap register carries its own maintenance invariants (§7 rules 1-6).
Until this gate existed they were enforced only by human review, which is how
six `IMPLEMENTED` rows came to be marked `已闭环` and how the "全表 50 条"
total drifted away from the real 62 rows across four revisions.

A gate is only evidence if its own tests actually run, so each rule below gets
a negative case: the gate must reject the defect, not merely report it.

Run with either:
    python3 scripts/tests/test_check_assurance_register.py
    python3 -m unittest discover -s scripts/tests -v
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "check_assurance_register.py"
REPO_ROOT = Path(__file__).resolve().parent.parent.parent


def run_gate(register_text: str, policy_text: str):
    """Run the assurance register gate over temporary copies of both tables."""
    with tempfile.TemporaryDirectory() as td:
        register_path = Path(td) / "assurance-gaps.md"
        register_path.write_text(register_text, encoding="utf-8")
        policy_path = Path(td) / "evidence-policy.md"
        policy_path.write_text(policy_text, encoding="utf-8")

        cmd = [
            sys.executable,
            str(SCRIPT),
            "--register",
            str(register_path),
            "--evidence-policy",
            str(policy_path),
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
        return proc.returncode, proc.stdout, proc.stderr


# A minimal register that satisfies every rule: three findings, all
# `IMPLEMENTED` / `待重新验证`, plus the GAP-EV rows, plus a §5 distribution
# that matches, plus a correct "全表 8 条" total.
GOOD_REGISTER = """# 登记

## 4. 主登记表

### 4.1 AUD-001 体系（`ABE-0xx`）

| 条目 | 标题 | 优先级 | 状态 | 证据锚点 | 归属 |
| --- | --- | --- | --- | --- | --- |
| ABE-001 | 一号条目 | P0 | `IMPLEMENTED` | `crates/x.rs:1` | 待重新验证 |
| ABE-002 | 二号条目 | P1 | `OPEN` | 无 | 待整改 |

### 4.2 AUD-005 体系（`AUD5-Fxx`）

| 条目 | 标题 | 优先级 | 状态 | 证据锚点 | 归属 |
| --- | --- | --- | --- | --- | --- |
| AUD5-F01 | 三号条目 | P0 | `VERIFIED` | `docs/reviews/r.md`（复核卡 `t_abc12345`） | 已闭环 |

### 4.3 证据策略缺口（`GAP-EV-0x`）

| 条目 | 标题 | 状态 | 证据锚点 | 归属 |
| --- | --- | --- | --- | --- |
| GAP-EV-01 | 缺口一 | `IMPLEMENTED` | `crates/y.rs:2` | 待重新验证 |
| GAP-EV-02 | 缺口二 | `IMPLEMENTED` | `crates/y.rs:3` | 待重新验证 |

## 5. 状态分布（按 AUD-005 主口径）

| 归属 | 条目数（AUD-005 体系） | 说明 |
| --- | --- | --- |
| 已闭环 | 1 | F01 |
| 待重新验证 | 0 | 无 |

合计 1 条。

**全表当前口径**：全表 **5** 条 = 4 条 finding + 1 条 GAP-EV；归属分布 已闭环 1 / 待重新验证 3 / 待整改 1。

## 8. 变更记录

| 版本 | 日期 | 变更 | 依据 |
| --- | --- | --- | --- |
| R1.0 | 2026-12-20 | 初版 | — |
"""

GOOD_POLICY = """# 策略

## 7. 证据缺口登记

| ID | 缺口 | 当前状态 | 触发条件 | 处置与证据 |
| --- | --- | --- | --- | --- |
| GAP-EV-01 | 缺口一 | `IMPLEMENTED` | 任何 | 证据 |
| GAP-EV-02 | 缺口二 | `IMPLEMENTED` | 任何 | 证据 |

上述五条已实现。

## 8. 变更记录
"""


def mutate(register_text: str = GOOD_REGISTER, policy_text: str = GOOD_POLICY) -> tuple[str, str]:
    return register_text, policy_text


class TestAssuranceRegisterGate(unittest.TestCase):
    def test_valid_register_passes(self):
        rc, stdout, stderr = run_gate(*mutate())
        self.assertEqual(rc, 0, f"expected pass, got rc={rc}: {stderr}")
        self.assertIn("ASSURANCE REGISTER GATE PASS", stdout)

    def test_closed_attribution_requires_verified_status(self):
        # Rule 6: `已闭环` is only allowed on `VERIFIED` rows.
        register = GOOD_REGISTER.replace(
            "| ABE-001 | 一号条目 | P0 | `IMPLEMENTED` | `crates/x.rs:1` | 待重新验证 |",
            "| ABE-001 | 一号条目 | P0 | `IMPLEMENTED` | `crates/x.rs:1` | 已闭环 |",
        )
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail for 已闭环 on an IMPLEMENTED row")
        self.assertIn("rule 6", stderr)
        self.assertIn("ABE-001", stderr)

    def test_unknown_status_is_rejected(self):
        register = GOOD_REGISTER.replace(
            "| ABE-002 | 二号条目 | P1 | `OPEN` | 无 | 待整改 |",
            "| ABE-002 | 二号条目 | P1 | `MAYBE` | 无 | 待整改 |",
        )
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail for an unknown status")
        self.assertIn("unknown status", stderr)

    def test_unknown_attribution_is_rejected(self):
        register = GOOD_REGISTER.replace(
            "| ABE-002 | 二号条目 | P1 | `OPEN` | 无 | 待整改 |",
            "| ABE-002 | 二号条目 | P1 | `OPEN` | 无 | 大概好了 |",
        )
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail for an unknown 归属")
        self.assertIn("unknown 归属", stderr)

    def test_verified_row_without_review_anchor_is_rejected(self):
        register = GOOD_REGISTER.replace(
            "| AUD5-F01 | 三号条目 | P0 | `VERIFIED` | `docs/reviews/r.md`（复核卡 `t_abc12345`） | 已闭环 |",
            "| AUD5-F01 | 三号条目 | P0 | `VERIFIED` | `crates/x.rs:9` | 已闭环 |",
        )
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail for a VERIFIED row without a review anchor")
        self.assertIn("independent-review anchor", stderr)

    def test_distribution_mismatch_is_rejected(self):
        register = GOOD_REGISTER.replace(
            "| 已闭环 | 1 | F01 |",
            "| 已闭环 | 2 | F01 |",
        )
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail when the §5 distribution disagrees with the rows")
        self.assertIn("distribution", stderr)

    def test_gap_ev_status_disagreement_is_rejected(self):
        policy = GOOD_POLICY.replace(
            "| GAP-EV-01 | 缺口一 | `IMPLEMENTED` | 任何 | 证据 |",
            "| GAP-EV-01 | 缺口一 | `OPEN` | 任何 | 证据 |",
        )
        rc, _, stderr = run_gate(GOOD_REGISTER, policy)
        self.assertNotEqual(rc, 0, "expected fail when the two tables disagree on GAP-EV status")
        self.assertIn("disagrees between tables", stderr)

    def test_missing_gap_ev_row_in_policy_is_rejected(self):
        policy = GOOD_POLICY.replace(
            "| GAP-EV-02 | 缺口二 | `IMPLEMENTED` | 任何 | 证据 |\n",
            "",
        )
        rc, _, stderr = run_gate(GOOD_REGISTER, policy)
        self.assertNotEqual(rc, 0, "expected fail when a GAP-EV row is absent from evidence-policy.md")
        self.assertIn("absent from evidence-policy.md", stderr)

    def test_prose_closure_claim_contradicting_register_is_rejected(self):
        # The table cells agree, but the prose claims closure the register
        # does not grant — this is the exact defect found in evidence-policy.md.
        policy = GOOD_POLICY.replace("上述五条已实现。", "上述五条已闭环。")
        rc, _, stderr = run_gate(GOOD_REGISTER, policy)
        self.assertNotEqual(rc, 0, "expected fail when the prose claims closure the register denies")
        self.assertIn("prose claims", stderr)

    def test_change_log_quoting_the_superseded_wording_is_allowed(self):
        # The §8 change log legitimately quotes the old wording when it
        # records what was corrected. Flagging that would make the fix
        # impossible to record — the gate must scope rule 5b to §7 prose.
        policy = GOOD_POLICY.replace(
            "上述五条已实现。",
            "上述五条已实现。\n\n## 8. 变更记录\n\n| 1.1 | 2026-12-20 | 原文写「上述五条已闭环」，已更正 | — |",
        )
        rc, stdout, stderr = run_gate(GOOD_REGISTER, policy)
        self.assertEqual(rc, 0, f"expected pass, got rc={rc}: {stderr}")

    def test_change_log_row_does_not_satisfy_the_prose_rule(self):
        # The reverse: a §7 *table* row containing the phrase is not prose,
        # so it must not be treated as the prose closure claim either.
        policy = GOOD_POLICY.replace(
            "| GAP-EV-01 | 缺口一 | `IMPLEMENTED` | 任何 | 证据 |",
            "| GAP-EV-01 | 缺口一 | `IMPLEMENTED` | 任何 | 上述五条已闭环 |",
        )
        rc, stdout, stderr = run_gate(GOOD_REGISTER, policy)
        self.assertEqual(rc, 0, f"expected pass, got rc={rc}: {stderr}")

    def test_wrong_distribution_in_labelled_aggregate_is_rejected(self):
        # Rule 7: the per-attribution split of the labelled current aggregate
        # must match the rows. The R1.20 aggregate claimed 待整改 2 while
        # exactly one row carried that attribution — the gate missed it
        # because rule 6 only checked the total.
        register = GOOD_REGISTER.replace(
            "归属分布 已闭环 1 / 待重新验证 3 / 待整改 1。",
            "归属分布 已闭环 1 / 待重新验证 3 / 待整改 2。",
        )
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail for a wrong 全表当前口径 distribution")
        self.assertIn("全表当前口径 states 待整改=2", stderr)
        self.assertIn("counts 1", stderr)

    def test_distribution_missing_a_term_is_rejected(self):
        register = GOOD_REGISTER.replace(
            "归属分布 已闭环 1 / 待重新验证 3 / 待整改 1。",
            "归属分布 已闭环 1 / 待重新验证 3。",
        )
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail when the aggregate omits an 归属 term")
        self.assertIn("is missing", stderr)
        self.assertIn("待整改", stderr)

    def test_missing_distribution_in_labelled_aggregate_is_rejected(self):
        register = GOOD_REGISTER.replace(
            "；归属分布 已闭环 1 / 待重新验证 3 / 待整改 1。",
            "。",
        )
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail when the aggregate states no 归属分布")
        self.assertIn("states no 归属分布", stderr)

    def test_wrong_labelled_total_is_rejected(self):
        register = GOOD_REGISTER.replace("全表 **5** 条", "全表 **50** 条")
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail for a wrong 全表 total")
        self.assertIn("全表 50 条", stderr)

    def test_missing_labelled_total_is_rejected(self):
        register = GOOD_REGISTER.replace("**全表当前口径**", "**口径**")
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail when no labelled aggregate is stated")
        self.assertIn("no labelled current aggregate", stderr)

    def test_stale_total_in_live_paragraph_is_rejected(self):
        # A stale count in a live (non-dated) paragraph is a defect even when
        # the labelled aggregate is correct — that is how the "全表 50 条"
        # figure survived in a live conclusion paragraph.
        register = GOOD_REGISTER.replace(
            "合计 1 条。",
            "合计 1 条。当前结论仍称全表 50 条。",
        )
        rc, _, stderr = run_gate(register, GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail for a stale total in a live paragraph")
        self.assertIn("live paragraph", stderr)

    def test_escaped_pipe_does_not_shift_columns(self):
        # A code cell containing an escaped pipe must not move the status or
        # attribution column; a naive split would report a bogus violation.
        register = GOOD_REGISTER.replace(
            "| ABE-001 | 一号条目 | P0 | `IMPLEMENTED` | `crates/x.rs:1` | 待重新验证 |",
            "| ABE-001 | 一号条目 \\| 带竖线 | P0 | `IMPLEMENTED` | `crates/x.rs:1` | 待重新验证 |",
        )
        rc, stdout, stderr = run_gate(register, GOOD_POLICY)
        self.assertEqual(rc, 0, f"expected pass, got rc={rc}: {stderr}")

    def test_empty_register_fails_closed(self):
        rc, _, stderr = run_gate("# 空文档\n", GOOD_POLICY)
        self.assertNotEqual(rc, 0, "expected fail for an empty register")
        self.assertIn("refusing to pass an empty register", stderr)

    def test_missing_register_file_fails_closed(self):
        with tempfile.TemporaryDirectory() as td:
            policy_path = Path(td) / "evidence-policy.md"
            policy_path.write_text(GOOD_POLICY, encoding="utf-8")
            proc = subprocess.run(
                [
                    sys.executable,
                    str(SCRIPT),
                    "--register",
                    str(Path(td) / "does-not-exist.md"),
                    "--evidence-policy",
                    str(policy_path),
                ],
                capture_output=True,
                text=True,
                timeout=30,
            )
        self.assertNotEqual(proc.returncode, 0, "expected fail for a missing register file")
        self.assertIn("not found", proc.stderr)

    def test_repository_register_passes_the_gate(self):
        """The real register in the repo must satisfy the gate it ships with."""
        proc = subprocess.run(
            [sys.executable, str(SCRIPT)],
            capture_output=True,
            text=True,
            timeout=30,
            cwd=REPO_ROOT,
        )
        self.assertEqual(
            proc.returncode,
            0,
            f"the repository's own register must pass the gate: {proc.stderr}",
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)

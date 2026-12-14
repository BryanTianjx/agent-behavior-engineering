#!/usr/bin/env python3
"""Negative regression tests for the Rust formatting gate (Issue #74).

Proves the gate fails on deliberately unformatted Rust, passes after
formatting, passes on the current tree, and that the CI quality job runs
downstream steps only after formatting succeeds (no skip / no swallowed error).
"""

from __future__ import annotations

import pathlib
import re
import subprocess
import tempfile
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
CI = REPO_ROOT / ".github" / "workflows" / "ci.yml"

# Deliberately not rustfmt output (no spaces after '{' / before ')', etc.).
UNFORMATTED = 'fn main(){\nlet x=1;\nif x==1{\nprintln!("hi");\n}\n}\n'


def _run(cmd: list[str], cwd: pathlib.Path | None = None) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)


class FormatGateNegativeTests(unittest.TestCase):
    def test_rustfmt_fails_on_deliberately_unformatted_fixture(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            target = pathlib.Path(td) / "unformatted.rs"
            target.write_text(UNFORMATTED, encoding="utf-8")
            result = _run(["rustfmt", "--check", "--edition", "2021", str(target)])
            self.assertNotEqual(
                result.returncode,
                0,
                "rustfmt --check must fail on deliberately unformatted Rust",
            )

    def test_rustfmt_passes_after_formatting(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            target = pathlib.Path(td) / "formatted.rs"
            target.write_text(UNFORMATTED, encoding="utf-8")
            formatted = _run(["rustfmt", "--edition", "2021", str(target)])
            self.assertEqual(formatted.returncode, 0, formatted.stderr)
            check = _run(["rustfmt", "--check", "--edition", "2021", str(target)])
            self.assertEqual(check.returncode, 0, check.stderr)

    def test_repository_current_tree_is_formatted(self) -> None:
        result = _run(["cargo", "fmt", "--all", "--check"], cwd=REPO_ROOT)
        self.assertEqual(
            result.returncode,
            0,
            f"cargo fmt --all --check must pass on the remediation tree:\n"
            f"{result.stdout}\n{result.stderr}",
        )

    def test_quality_job_gate_order_and_no_skip(self) -> None:
        text = CI.read_text(encoding="utf-8")
        start = text.index("name: Format / Lint / Build / Test")
        end = text.index("# Storage path safety", start)
        job = text[start:end]

        names = re.findall(r"^\s*-\s*name:\s*(.+?)\s*$", job, flags=re.MULTILINE)
        positions = {name: job.index(f"name: {name}") for name in names}
        ordered = [
            "Check formatting",
            "Clippy (deny warnings)",
            "Build",
            "Test",
            "Dependency audit",
        ]
        present = [name for name in ordered if name in positions]
        self.assertEqual(present, ordered, f"missing quality job steps: {ordered}")
        index = [positions[name] for name in ordered]
        self.assertEqual(index, sorted(index), "quality steps are not in fail-fast order")

        fmt_block = job[job.index("name: Check formatting"):job.index("name: Clippy")]
        self.assertNotIn("continue-on-error", fmt_block)
        self.assertNotIn("if:", fmt_block)
        self.assertNotIn("|| true", fmt_block)


if __name__ == "__main__":
    unittest.main(verbosity=2)
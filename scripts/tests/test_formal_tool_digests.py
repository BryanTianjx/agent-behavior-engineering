#!/usr/bin/env python3
"""Regression tests for pinned formal-tool artifact digests (Issue #78).

Verifies that .github/workflows/ci.yml pins SHA-256 digests for the TLA+ TLC
and Alloy Analyzer JARs, verifies them before execution, and that the
verification is fail-closed (tamper / missing digest must not pass).
"""

from __future__ import annotations

import hashlib
import pathlib
import re
import subprocess
import tempfile
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
CI = REPO_ROOT / ".github" / "workflows" / "ci.yml"

TLA_SHA = "936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88"
ALLOY_SHA = "6b8c1cb5bc93bedfc7c61435c4e1ab6e688a242dc702a394628d9a9801edb78d"


def _between(text: str, start: str, end: str) -> str:
    try:
        begin = text.index(start)
        finish = text.index(end, begin)
    except ValueError as exc:  # pragma: no cover - workflow layout regression
        raise AssertionError(f"could not locate workflow section {start!r}..{end!r}") from exc
    return text[begin:finish]


class FormalToolDigestTests(unittest.TestCase):
    def test_both_tools_pin_and_verify_before_execution(self) -> None:
        text = CI.read_text(encoding="utf-8")
        tla_download = _between(
            text, "name: Download pinned TLC artifact", "name: Build abe-formal-tla"
        )
        alloy_download = _between(
            text, "name: Download pinned Alloy artifact", "name: Build abe-formal-alloy"
        )

        for name, block, digest in (
            ("TLC", tla_download, TLA_SHA),
            ("Alloy", alloy_download, ALLOY_SHA),
        ):
            with self.subTest(tool=name):
                self.assertIn(digest, block, f"{name} digest is not pinned")
                self.assertRegex(digest, r"^[0-9a-f]{64}$", f"{name} is not SHA-256 hex")
                self.assertNotIn("TODO", block, f"{name} has a placeholder digest")
                self.assertIn(
                    "echo \"" + digest + "  $RUNNER_TEMP/",
                    block,
                    f"{name} does not pipe its pinned digest into sha256sum -c",
                )
                self.assertIn("sha256sum -c -", block, f"{name} is not verified with sha256sum -c")
                self.assertNotIn("|| true", block, f"{name} verification swallows failures")
                self.assertNotIn("continue-on-error", block, f"{name} verification is non-failing")
                self.assertLess(
                    block.index("sha256sum -c"),
                    block.index("ABE_"),
                    f"{name} artifact is exported before digest verification",
                )

    def test_verification_precedes_model_check_step(self) -> None:
        text = CI.read_text(encoding="utf-8")
        for tool, download, build, run, upload in (
            (
                "TLC",
                "name: Download pinned TLC artifact",
                "name: Build abe-formal-tla",
                "name: Run TLC integration tests",
                "name: Upload TLC evidence",
            ),
            (
                "Alloy",
                "name: Download pinned Alloy artifact",
                "name: Build abe-formal-alloy",
                "name: Run Alloy integration tests",
                "name: Upload Alloy evidence",
            ),
        ):
            with self.subTest(tool=tool):
                positions = [text.index(step) for step in (download, build, run, upload)]
                self.assertEqual(positions, sorted(positions), f"{tool} steps are out of order")
                self.assertIn("sha256sum -c", text[positions[0]:positions[1]])

    def test_sha256sum_gate_rejects_tamper_and_missing_digest(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            jar = pathlib.Path(td) / "tool.jar"
            jar.write_bytes(b"fake-formal-tool")
            good = hashlib.sha256(jar.read_bytes()).hexdigest()

            ok = subprocess.run(
                f'echo "{good}  {jar}" | sha256sum -c -',
                shell=True,
                capture_output=True,
                text=True,
            )
            self.assertEqual(ok.returncode, 0, ok.stderr)

            jar.write_bytes(b"tampered-formal-tool")
            bad = subprocess.run(
                f'echo "{good}  {jar}" | sha256sum -c -',
                shell=True,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(bad.returncode, 0, "tampered artifact must fail the digest gate")

            malformed = subprocess.run(
                f'echo "  {jar}" | sha256sum -c -',
                shell=True,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(malformed.returncode, 0, "missing digest must fail closed")


if __name__ == "__main__":
    unittest.main(verbosity=2)
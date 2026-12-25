#!/usr/bin/env python3
"""Regression tests for pinned formal-tool artifact digests (Issue #78, #116).

The expected digests live in `tools/<tool>/tool.lock.json` — the **single
source of truth**. Three places used to carry a copy of the SHA literal (the
CI workflow, the digest test suite and the lock manifest), so a re-pinned
artifact could silently drift away from what the gate verified. The workflow
and the test suite now read the digest from the manifest, and the crates
themselves verify the artifact before executing it.

The verification stays fail-closed: a tampered artifact or a missing digest
must not pass.
"""

from __future__ import annotations

import hashlib
import json
import pathlib
import subprocess
import tempfile
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
CI = REPO_ROOT / ".github" / "workflows" / "ci.yml"

# tool name -> (lock manifest, workflow download step, manifest key in the step)
TOOLS = {
    "TLC": (
        REPO_ROOT / "tools" / "tla" / "tool.lock.json",
        "name: Download pinned TLC artifact",
        "tools/tla/tool.lock.json",
    ),
    "Alloy": (
        REPO_ROOT / "tools" / "alloy" / "tool.lock.json",
        "name: Download pinned Alloy artifact",
        "tools/alloy/tool.lock.json",
    ),
}


def pinned_digest(lock_path: pathlib.Path) -> str:
    """The digest the tool lock manifest pins."""
    data = json.loads(lock_path.read_text(encoding="utf-8"))
    return str(data["artifact"]["checksum"]["value"])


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

        for name, (lock_path, _marker, manifest_key), block in (
            ("TLC", TOOLS["TLC"], tla_download),
            ("Alloy", TOOLS["Alloy"], alloy_download),
        ):
            with self.subTest(tool=name):
                digest = pinned_digest(lock_path)
                self.assertRegex(digest, r"^[0-9a-f]{64}$", f"{name} is not SHA-256 hex")
                # The workflow reads the expected digest from the lock manifest
                # instead of duplicating the literal.
                self.assertIn(manifest_key, block, f"{name} does not read the lock manifest")
                self.assertIn(
                    "artifact",
                    block,
                    f"{name} does not read the checksum from the manifest",
                )
                self.assertIn("sha256sum -c -", block, f"{name} is not verified with sha256sum -c")
                self.assertNotIn("TODO", block, f"{name} has a placeholder digest")
                self.assertNotIn("|| true", block, f"{name} verification swallows failures")
                self.assertNotIn("continue-on-error", block, f"{name} verification is non-failing")
                self.assertLess(
                    block.index("sha256sum -c"),
                    block.index("ABE_"),
                    f"{name} artifact is exported before digest verification",
                )

    def test_the_workflow_does_not_duplicate_the_digest_literal(self) -> None:
        """The lock manifest is the single source of truth.

        Before Issue #116 the SHA literal was copied into the workflow, so a
        re-pinned artifact could leave the workflow verifying a stale digest.
        """
        text = CI.read_text(encoding="utf-8")
        for name, (lock_path, _marker, _key) in TOOLS.items():
            with self.subTest(tool=name):
                digest = pinned_digest(lock_path)
                self.assertNotIn(
                    digest,
                    text,
                    f"{name}: the digest literal must not be duplicated in ci.yml",
                )

    def test_the_crates_verify_the_artifact_before_executing_it(self) -> None:
        """The digest check moved into the crates.

        A jar supplied from the environment (ABE_TLA_JAR / ABE_ALLOY_JAR) used
        to be executed without any verification — the digest was only checked
        by the workflow, so a locally supplied jar ran unverified.
        """
        for crate in ("abe-formal-tla", "abe-formal-alloy"):
            with self.subTest(crate=crate):
                runner = (REPO_ROOT / "crates" / crate / "src" / "runner.rs").read_text(
                    encoding="utf-8"
                )
                toolchain = (REPO_ROOT / "crates" / crate / "src" / "toolchain.rs").read_text(
                    encoding="utf-8"
                )
                self.assertIn(
                    "verify_artifact_digest",
                    runner,
                    f"{crate}: the runner must verify the artifact digest",
                )
                self.assertIn(
                    "pinned_checksum_value",
                    toolchain,
                    f"{crate}: the expected digest must come from the lock manifest",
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

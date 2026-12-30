#!/usr/bin/env python3
"""Unit tests for scripts/check_reparse_coverage.py (ABE-TD-016 / ABE-TD-017).

A Windows reparse-boundary case that cannot run prints `ABE-STORAGE-SKIP` and
returns early — it still reports "ok", and stdout is captured for passing
tests, so the marker is invisible without `--nocapture`. An earlier evidence
file therefore read "10 passed / 0 ignored" while seven assertions had been
silently removed.

The gate must turn that into a verdict. It must fail closed on a variant that
vanished, on a skip of a capability every host has, on a skip of a capability
the caller declared required, and on a skip the contract does not declare — and
it must not fail on an honestly reported skip of a capability the caller did
not require.

Run with either:
    python3 scripts/tests/test_check_reparse_coverage.py
    python3 -m unittest discover -s scripts/tests -v
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "check_reparse_coverage.py"

DECLARATION = (
    "ABE-REPARSE-CAPABILITIES: td016_dir=privilege, td016_file=privilege, "
    "td016_junction=junction, td017_wsl=wsl"
)

ALL_EXECUTED = f"""{DECLARATION}
test td016_dir ... ok
test td016_file ... ok
test td016_junction ... ok
test td017_wsl ... ok
test result: ok. 4 passed; 0 failed; 0 ignored
"""

PRIVILEGE_SKIPPED = f"""{DECLARATION}
ABE-STORAGE-SKIP: td016_dir — the platform refused a directory symlink (raw_os_error=Some(1314)); this needs Developer Mode or administrator rights
test td016_dir ... ok
test td016_file ... ok
test td016_junction ... ok
test td017_wsl ... ok
test result: ok. 4 passed; 0 failed; 0 ignored
"""

WSL_SKIPPED = f"""{DECLARATION}
test td016_dir ... ok
test td016_file ... ok
test td016_junction ... ok
ABE-STORAGE-SKIP: td017_wsl — exit=Some(1), stderr=wsl.exe not found
test td017_wsl ... ok
test result: ok. 4 passed; 0 failed; 0 ignored
"""

JUNCTION_SKIPPED = f"""{DECLARATION}
test td016_dir ... ok
test td016_file ... ok
ABE-STORAGE-SKIP: td016_junction — mklink /J failed
test td016_junction ... ok
test td017_wsl ... ok
test result: ok. 4 passed; 0 failed; 0 ignored
"""

# The marker can be interleaved with the harness's own output.
MARKER_MID_LINE = f"""{DECLARATION}
test td016_dir ... ABE-STORAGE-SKIP: td016_dir — the platform refused a directory symlink (raw_os_error=Some(1314))
ok
test td016_file ... ok
test td016_junction ... ok
test td017_wsl ... ok
test result: ok. 4 passed; 0 failed; 0 ignored
"""

VARIANT_MISSING = f"""{DECLARATION}
test td016_dir ... ok
test td016_junction ... ok
test td017_wsl ... ok
test result: ok. 3 passed; 0 failed; 0 ignored
"""

NO_DECLARATION = """test td016_dir ... ok
test result: ok. 1 passed; 0 failed; 0 ignored
"""

UNDECLARED_SKIP = f"""{DECLARATION}
ABE-STORAGE-SKIP: td999_undeclared — something failed
test td999_undeclared ... ok
test td016_dir ... ok
test td016_file ... ok
test td016_junction ... ok
test td017_wsl ... ok
test result: ok. 5 passed; 0 failed; 0 ignored
"""


def run_gate(output: Path, *required: str, report_only: bool = False) -> subprocess.CompletedProcess:
    command = [sys.executable, str(SCRIPT), "--output", str(output)]
    for capability in required:
        command += ["--require-capability", capability]
    if report_only:
        command.append("--report-only")
    return subprocess.run(command, capture_output=True, text=True, timeout=60)


class ReparseCoverageGateTests(unittest.TestCase):
    """The gate judges real coverage and rejects every disguised gap."""

    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.output = Path(self._tmp.name) / "reparse.out"

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def gate(
        self, text: str, *required: str, report_only: bool = False
    ) -> subprocess.CompletedProcess:
        self.output.write_text(text, encoding="utf-8")
        return run_gate(self.output, *required, report_only=report_only)

    # ---------------------------------------------------------------- happy

    def test_all_variants_executed_passes(self) -> None:
        result = self.gate(ALL_EXECUTED)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("REPARSE-COVERAGE PASS", result.stdout)
        self.assertIn("4/4 variants really executed", result.stdout)

    def test_privilege_skip_is_reported_when_not_required(self) -> None:
        result = self.gate(PRIVILEGE_SKIPPED)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("REPARSE-COVERAGE NOTE", result.stdout)
        self.assertIn("3/4 variants really executed", result.stdout)

    def test_wsl_skip_is_reported_when_not_required(self) -> None:
        result = self.gate(WSL_SKIPPED)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("REPARSE-COVERAGE NOTE", result.stdout)

    def test_marker_interleaved_with_the_harness_is_detected(self) -> None:
        result = self.gate(MARKER_MID_LINE)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("3/4 variants really executed", result.stdout)

    # ---------------------------------------------------------------- fails

    def test_privilege_skip_fails_when_the_capability_is_required(self) -> None:
        result = self.gate(PRIVILEGE_SKIPPED, "privilege")
        self.assertEqual(result.returncode, 1)
        self.assertIn("declared required for this run", result.stderr)

    def test_wsl_skip_fails_when_the_capability_is_required(self) -> None:
        result = self.gate(WSL_SKIPPED, "wsl")
        self.assertEqual(result.returncode, 1)
        self.assertIn("declared required for this run", result.stderr)

    def test_junction_skip_always_fails(self) -> None:
        result = self.gate(JUNCTION_SKIPPED)
        self.assertEqual(result.returncode, 1)
        self.assertIn("not an environment excuse", result.stderr)

    def test_missing_variant_fails(self) -> None:
        result = self.gate(VARIANT_MISSING)
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing from the run", result.stderr)

    def test_missing_declaration_fails(self) -> None:
        result = self.gate(NO_DECLARATION)
        self.assertEqual(result.returncode, 1)
        self.assertIn("cannot be judged", result.stderr)

    def test_undeclared_skip_fails(self) -> None:
        result = self.gate(UNDECLARED_SKIP)
        self.assertEqual(result.returncode, 1)
        self.assertIn("contract is out of date", result.stderr)

    def test_report_only_never_fails_but_reports(self) -> None:
        result = self.gate(JUNCTION_SKIPPED, report_only=True)
        self.assertEqual(result.returncode, 0)
        self.assertIn("REPARSE-COVERAGE WOULD-FAIL", result.stdout)
        self.assertIn("1 would-be failure(s)", result.stdout)

    def test_missing_output_file_fails_closed(self) -> None:
        result = run_gate(self.output)
        self.assertEqual(result.returncode, 1)
        self.assertIn("REPARSE-COVERAGE FAIL", result.stderr)


if __name__ == "__main__":
    unittest.main()

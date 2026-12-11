#!/usr/bin/env python3
"""Regression tests for the frontend npm-audit exception gate."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
CHECKER = REPO_ROOT / "scripts" / "check_frontend_audit_exceptions.py"
FUTURE = "2099-12-31T00:00:00Z"


def advisory(url_id: str, title: str) -> dict:
    return {"url": f"https://github.com/advisories/{url_id}", "title": title}


def exception(advisory_id: str, dependency: str, package_aliases: list[str] | None = None) -> dict:
    result = {
        "advisory_id": advisory_id,
        "dependency": dependency,
        "owner": "security@example.com",
        "rationale": "Covered by a time-bounded, reviewed exception.",
        "scope": "frontend dev dependency",
        "expiry": FUTURE,
    }
    if package_aliases is not None:
        result["package_aliases"] = package_aliases
    return result


class FrontendAuditGateTests(unittest.TestCase):
    def run_gate(self, report: dict, exceptions: list[dict]) -> subprocess.CompletedProcess[str]:
        with tempfile.TemporaryDirectory() as td:
            report_path = Path(td) / "audit.json"
            exceptions_path = Path(td) / "exceptions.json"
            report_path.write_text(json.dumps(report), encoding="utf-8")
            exceptions_path.write_text(
                json.dumps({"schema": "frontend-audit-exceptions/v1", "exceptions": exceptions}),
                encoding="utf-8",
            )
            return subprocess.run(
                [sys.executable, str(CHECKER), str(report_path), str(exceptions_path)],
                capture_output=True, text=True, check=False,
            )

    def make_report(self, via: list[dict]) -> dict:
        return {
            "metadata": {"vulnerabilities": {"total": 1}},
            "vulnerabilities": {
                "sample-package": {
                    "dependency": "sample-package", "severity": "critical", "via": via,
                }
            },
        }

    def test_all_advisories_must_be_covered(self) -> None:
        first, second = "GHSA-AAAA-BBBB-CCCC", "GHSA-DDDD-EEEE-FFFF"
        report = self.make_report([advisory(first, "first"), advisory(second, "second")])
        result = self.run_gate(report, [exception(first, "sample-package")])
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(second, result.stderr)

    def test_all_individually_covered_advisories_pass(self) -> None:
        first, second = "GHSA-AAAA-BBBB-CCCC", "GHSA-DDDD-EEEE-FFFF"
        report = self.make_report([advisory(first, "first"), advisory(second, "second")])
        result = self.run_gate(report, [
            exception(first, "sample-package"), exception(second, "sample-package"),
        ])
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_transitive_advisory_matches_vulnerable_package_not_parent(self) -> None:
        advisory_id = "GHSA-AAAA-BBBB-CCCC"
        report = {
            "metadata": {"vulnerabilities": {"total": 1}},
            "vulnerabilities": {
                "vitest": {
                    "dependency": "vitest", "severity": "critical",
                    "via": [advisory(advisory_id, "Vitest issue in @vitest/mocker")],
                }
            },
        }
        result = self.run_gate(
            report, [exception(advisory_id, "@vitest/mocker", ["vitest"])],
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_package_alias_must_be_explicit_and_exact(self) -> None:
        advisory_id = "GHSA-AAAA-BBBB-CCCC"
        report = self.make_report([advisory(advisory_id, "critical advisory")])
        result = self.run_gate(
            report, [exception(advisory_id, "vulnerable-transitive-package", ["some-other-parent"])],
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("explicit package_aliases", result.stderr)

    def test_exception_for_wrong_dependency_does_not_apply(self) -> None:
        advisory_id = "GHSA-AAAA-BBBB-CCCC"
        report = self.make_report([advisory(advisory_id, "critical advisory")])
        result = self.run_gate(report, [exception(advisory_id, "other-package")])
        self.assertNotEqual(result.returncode, 0)

    def test_npm_error_report_fails_closed(self) -> None:
        result = self.run_gate({"error": {"code": "ENOAUDIT", "summary": "audit unavailable"}}, [])
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("error report", result.stderr)

    def test_incomplete_report_fails_closed(self) -> None:
        result = self.run_gate({"metadata": {}}, [])
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("vulnerabilities object", result.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)

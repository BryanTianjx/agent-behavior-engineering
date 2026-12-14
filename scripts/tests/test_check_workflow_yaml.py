#!/usr/bin/env python3
"""Unit tests for scripts/check_workflow_yaml.py (Issue #44, ABE-AUD-003 AUD3-F01).

A workflow that does not parse produces no jobs at all, so the run reports
success while executing nothing. These tests pin the three required fixtures:
an isolated root-level pipe and a broken job indentation must fail, and a valid
workflow must pass.
"""

import subprocess
import sys
from pathlib import Path

TESTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TESTS_DIR.parent.parent
SCRIPT = REPO_ROOT / "scripts" / "check_workflow_yaml.py"
FIXTURES = TESTS_DIR / "fixtures"


def run_gate(workflow, required_jobs=None):
    cmd = [sys.executable, str(SCRIPT), str(workflow)]
    for job in required_jobs or []:
        cmd += ["--require-job", job]
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
    return proc.returncode, proc.stdout, proc.stderr


def test_root_level_pipe_fixture_fails():
    rc, _, stderr = run_gate(FIXTURES / "invalid_root_pipe.yml")
    assert rc != 0, "expected fail for a workflow with an isolated root-level pipe"
    assert "does not parse" in stderr


def test_invalid_indentation_fixture_fails():
    rc, _, stderr = run_gate(FIXTURES / "invalid_indentation.yml")
    assert rc != 0, "expected fail for a workflow with invalid job indentation"
    assert "does not parse" in stderr


def test_valid_fixture_passes():
    rc, stdout, stderr = run_gate(FIXTURES / "valid_workflow.yml")
    assert rc == 0, "expected pass for a valid workflow, got rc=%s: %s" % (rc, stderr)
    assert "WORKFLOW YAML GATE PASS" in stdout


def test_missing_required_job_fails():
    rc, _, stderr = run_gate(FIXTURES / "valid_workflow.yml", required_jobs=["mutation-testing"])
    assert rc != 0, "expected fail when a required job is missing"
    assert "required job 'mutation-testing' is missing" in stderr


def test_missing_workflow_file_fails():
    rc, _, stderr = run_gate(FIXTURES / "does_not_exist.yml")
    assert rc != 0, "expected fail for a missing workflow file"
    assert "not found" in stderr


def test_repository_ci_workflow_is_valid():
    required = [
        "quality",
        "path-safety",
        "schema-fixtures",
        "ir-schema-compatibility",
        "release-artifacts",
        "formal-tla",
        "formal-alloy",
        "license-sbom-consistency",
        "adr-consistency",
        "gate-self-tests",
        "fuzz-testing",
        "mutation-testing",
        "quality-deep",
    ]
    rc, stdout, stderr = run_gate(REPO_ROOT / ".github" / "workflows" / "ci.yml",
                                   required_jobs=required)
    assert rc == 0, "expected the repository CI workflow to be valid, got rc=%s: %s" % (rc, stderr)
    assert "WORKFLOW YAML GATE PASS" in stdout


def test_repository_frontend_workflow_is_valid():
    rc, stdout, stderr = run_gate(REPO_ROOT / ".github" / "workflows" / "frontend.yml")
    assert rc == 0, "expected the repository frontend workflow to be valid, got rc=%s: %s" % (rc, stderr)


if __name__ == "__main__":
    import traceback
    tests = [v for k, v in sorted(globals().items()) if k.startswith("test_") and callable(v)]
    passed = 0
    failed = 0
    for t in tests:
        try:
            t()
            print("PASS: %s" % t.__name__)
            passed += 1
        except Exception:
            print("FAIL: %s" % t.__name__)
            traceback.print_exc()
            failed += 1
    print("\n%d passed, %d failed out of %d" % (passed, failed, len(tests)))
    sys.exit(1 if failed else 0)

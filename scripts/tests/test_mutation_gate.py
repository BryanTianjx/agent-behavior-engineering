#!/usr/bin/env python3
"""Unit tests for scripts/mutation_gate.py (ABE-AUD-003 R1.0, AUD3-F09 / Issue #52)."""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "mutation_gate.py"


def run_gate(report: dict, exceptions: list | None = None, min_score: float = 80.0) -> tuple[int, str, str]:
    """Run the mutation gate script as a subprocess and return (rc, stdout, stderr)."""
    with tempfile.NamedTemporaryFile(mode="w", suffix=".json", delete=False) as f:
        json.dump(report, f)
        rpath = f.name
    try:
        epath = "config/mutation-exceptions.json"
        if exceptions is not None:
            with tempfile.NamedTemporaryFile(mode="w", suffix=".json", delete=False) as f:
                json.dump(exceptions, f)
                epath = f.name
        try:
            proc = subprocess.run(
                [sys.executable, str(SCRIPT), "--report", rpath, "--exceptions", epath,
                 "--min-score", str(min_score)],
                capture_output=True, text=True, timeout=30,
            )
            return proc.returncode, proc.stdout, proc.stderr
        finally:
            if exceptions is not None:
                os.unlink(epath)
    finally:
        os.unlink(rpath)


def make_report(total: int, killed: int, mutants: list | None = None) -> dict:
    return {"summary": {"total": total, "killed": killed, "surviving": total - killed,
                        "mutants": mutants or []}}


def test_passing_score():
    rc, _, _ = run_gate(make_report(100, 85))
    assert rc == 0, f"expected pass, got rc={rc}"


def test_below_threshold():
    rc, _, stderr = run_gate(make_report(100, 70))
    assert rc != 0, f"expected fail, got rc={rc}"
    assert "below minimum" in stderr


def test_exact_threshold():
    rc, _, _ = run_gate(make_report(100, 80))
    assert rc == 0, f"expected pass at exact threshold, got rc={rc}"


def test_zero_mutants():
    rc, __, stderr = run_gate(make_report(0, 0))
    assert rc != 0
    assert "zero mutants" in stderr


def test_missing_report():
    proc = subprocess.run(
        [sys.executable, str(SCRIPT), "--report", "/nonexistent/report.json"],
        capture_output=True, text=True, timeout=30,
    )
    assert proc.returncode != 0
    assert "not found" in proc.stderr


def test_invalid_json_report():
    with tempfile.NamedTemporaryFile(mode="w", suffix=".json", delete=False) as f:
        f.write("{not valid json")
        rpath = f.name
    try:
        proc = subprocess.run(
            [sys.executable, str(SCRIPT), "--report", rpath],
            capture_output=True, text=True, timeout=30,
        )
        assert proc.returncode != 0
        assert "not valid JSON" in proc.stderr
    finally:
        os.unlink(rpath)


def test_critical_mutant_survives_no_exception():
    report = make_report(10, 9, [{"id": "m1", "file": "trust.rs", "status": "survived"}])
    rc, _, stderr = run_gate(report)
    assert rc != 0
    assert "critical mutant" in stderr.lower()


def test_critical_mutant_survives_with_exception():
    exceptions = [{"mutant_id": "m1", "owner": "team@example.com",
                   "justification": "equivalent", "expiry": "2027-12-31T00:00:00Z"}]
    report = make_report(10, 9, [{"id": "m1", "file": "trust.rs", "status": "survived"}])
    rc, _, _ = run_gate(report, exceptions)
    assert rc == 0, f"expected pass with exception, got rc={rc}"


def test_non_critical_survivor_no_exception():
    report = make_report(10, 9, [{"id": "m1", "file": "abe-core/src/foo.rs", "status": "survived"}])
    rc, _, stderr = run_gate(report)
    assert rc != 0
    assert "without exception" in stderr


def test_non_critical_survivor_with_exception():
    exceptions = [{"mutant_id": "m1", "owner": "team@example.com",
                   "justification": "equivalent", "expiry": "2027-12-31T00:00:00Z"}]
    report = make_report(10, 9, [{"id": "m1", "file": "abe-core/src/foo.rs", "status": "survived"}])
    rc, _, _ = run_gate(report, exceptions)
    assert rc == 0


def test_exception_missing_owner():
    exceptions = [{"justification": "j", "expiry": "2027-12-31T00:00:00Z"}]
    report = make_report(100, 100)
    rc, _, stderr = run_gate(report, exceptions)
    # Gate passes (all killed) but exception validation warns
    assert rc == 0
    assert "missing required field: owner" in stderr


def test_exception_expired():
    exceptions = [{"mutant_id": "m1", "owner": "t@example.com",
                   "justification": "j", "expiry": "2000-01-01T00:00:00Z"}]
    report = make_report(10, 9, [{"id": "m1", "file": "foo.rs", "status": "survived"}])
    rc, _, stderr = run_gate(report, exceptions)
    assert rc != 0
    assert "missing required field: expiry" not in stderr  # expiry present but expired
    assert "without exception" in stderr  # expired exception doesn't count


def test_killed_mutants_ignored():
    report = make_report(10, 10, [{"id": "m1", "file": "trust.rs", "status": "killed"}])
    rc, _, _ = run_gate(report)
    assert rc == 0


def test_min_score_configurable():
    report = make_report(100, 75)
    rc, _, _ = run_gate(report, min_score=70.0)
    assert rc == 0, f"expected pass with min_score=70, got rc={rc}"


if __name__ == "__main__":
    import traceback
    tests = [v for k, v in sorted(globals().items()) if k.startswith("test_") and callable(v)]
    passed = 0
    failed = 0
    for t in tests:
        try:
            t()
            print(f"PASS: {t.__name__}")
            passed += 1
        except Exception:
            print(f"FAIL: {t.__name__}")
            traceback.print_exc()
            failed += 1
    print(f"\n{passed} passed, {failed} failed out of {len(tests)}")
    sys.exit(1 if failed else 0)

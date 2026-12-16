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
    # An exception without an owner is not a valid waiver: it fails the gate
    # (Issue #52: "create an exception without owner/expiry/justification —
    # each must fail the gate").
    assert rc != 0, f"expected fail for exception without owner, got rc={rc}"
    assert "missing required field: owner" in stderr


def test_exception_missing_justification():
    exceptions = [{"owner": "t@example.com", "expiry": "2027-12-31T00:00:00Z"}]
    rc, _, stderr = run_gate(make_report(100, 100), exceptions)
    assert rc != 0, f"expected fail for exception without justification, got rc={rc}"
    assert "missing required field: justification" in stderr


def test_exception_missing_expiry():
    exceptions = [{"owner": "t@example.com", "justification": "j"}]
    rc, _, stderr = run_gate(make_report(100, 100), exceptions)
    assert rc != 0, f"expected fail for exception without expiry, got rc={rc}"
    assert "missing required field: expiry" in stderr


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


# ---------------------------------------------------------------------------
# cargo-mutants 27.x `outcomes.json` shape (the shape CI actually produces)
# ---------------------------------------------------------------------------


def make_v27_report(
    total: int,
    caught: int,
    missed: int,
    outcomes: list | None = None,
    **overrides,
) -> dict:
    """Build a cargo-mutants 27.x outcomes.json report."""
    report = {
        "total_mutants": total,
        "caught": caught,
        "timeout": 0,
        "missed": missed,
        "unviable": 0,
        "outcomes": outcomes if outcomes is not None else [],
    }
    report.update(overrides)
    return report


def v27_outcome(name: str, status: str, file: str = "trust.rs") -> dict:
    return {
        "summary": status,
        "scenario": {"Mutant": {"name": name, "file": file}},
    }


def test_v27_valid_report_passes():
    outcomes = [
        v27_outcome("m1", "CaughtMutant", file="trust.rs"),
        v27_outcome("m2", "CaughtMutant", file="trust.rs"),
        v27_outcome("m3", "CaughtMutant", file="crates/abe-core/src/misc.rs"),
    ]
    rc, stdout, stderr = run_gate(make_v27_report(3, 3, 0, outcomes))
    assert rc == 0, f"expected pass for a consistent v27 report, got rc={rc}: {stderr}"
    assert "MUTATION GATE PASS" in stdout


def test_v27_survivor_with_valid_exception_passes():
    outcomes = [v27_outcome(f"m{i}", "CaughtMutant", file="trust.rs") for i in range(1, 10)]
    outcomes.append(v27_outcome("survivor-1", "MissedMutant", file="trust.rs"))
    exceptions = [{
        "mutant_id": "survivor-1",
        "owner": "t@example.com",
        "justification": "reviewed, equivalent assertion",
        "expiry": "2027-12-31T00:00:00Z",
    }]
    rc, stdout, stderr = run_gate(make_v27_report(10, 9, 1, outcomes), exceptions)
    assert rc == 0, f"expected pass with a valid exception, got rc={rc}: {stderr}"
    assert "MUTATION GATE PASS" in stdout


def test_v27_total_mismatch_fails():
    # total_mutants disagrees with the number of parsed outcomes.
    outcomes = [v27_outcome("m1", "CaughtMutant")]
    rc, _, stderr = run_gate(make_v27_report(5, 1, 0, outcomes))
    assert rc != 0, f"expected fail on total/outcome mismatch, got rc={rc}"
    assert "inconsistent" in stderr


def test_v27_count_mismatch_fails():
    # The top-level caught count disagrees with the parsed outcomes.
    outcomes = [v27_outcome("m1", "CaughtMutant"), v27_outcome("m2", "MissedMutant")]
    rc, _, stderr = run_gate(make_v27_report(2, 5, 0, outcomes))
    assert rc != 0, f"expected fail on caught/outcome mismatch, got rc={rc}"
    assert "inconsistent" in stderr


def test_v27_malformed_outcome_fails():
    outcomes = [v27_outcome("m1", "CaughtMutant"), "not-an-object"]
    rc, _, stderr = run_gate(make_v27_report(2, 2, 0, outcomes))
    assert rc != 0, f"expected fail on malformed outcome, got rc={rc}"
    assert "must be an object" in stderr


def test_v27_missing_scenario_fails():
    outcomes = [{"summary": "CaughtMutant"}]
    rc, _, stderr = run_gate(make_v27_report(1, 1, 0, outcomes))
    assert rc != 0, f"expected fail on missing scenario, got rc={rc}"
    assert "missing the 'scenario' field" in stderr


def test_v27_mutant_not_an_object_fails():
    outcomes = [{"summary": "CaughtMutant", "scenario": {"Mutant": "nope"}}]
    rc, _, stderr = run_gate(make_v27_report(1, 1, 0, outcomes))
    assert rc != 0, f"expected fail on malformed mutant, got rc={rc}"
    assert "scenario.Mutant must be an object" in stderr


def test_v27_unknown_status_fails():
    outcomes = [v27_outcome("m1", "SomethingElseMutant")]
    rc, _, stderr = run_gate(make_v27_report(1, 0, 0, outcomes))
    assert rc != 0, f"expected fail on unknown status, got rc={rc}"
    assert "unrecognised cargo-mutants outcome status" in stderr


def test_v27_baseline_outcome_is_not_a_mutant():
    # A baseline outcome carries no Mutant scenario: it is skipped, and the totals
    # must still reconcile.
    outcomes = [
        {"summary": "Baseline", "scenario": {"Baseline": {}}},
        v27_outcome("m1", "CaughtMutant"),
    ]
    rc, _, stderr = run_gate(make_v27_report(1, 1, 0, outcomes))
    assert rc == 0, f"expected baseline outcome to be ignored, got rc={rc}: {stderr}"


def test_v27_string_baseline_is_skipped():
    # cargo-mutants 27.x CI output emits the baseline as a string scenario, not an
    # object; it must be skipped without hiding a real mutant schema violation.
    outcomes = [{"scenario": "Baseline", "summary": "Success"}]
    outcomes += [v27_outcome(f"m{i}", "CaughtMutant") for i in range(1, 10)]
    outcomes.append(v27_outcome("m10", "UnviableMutant"))
    rc, _, stderr = run_gate(make_v27_report(10, 9, 0, outcomes, unviable=1))
    assert rc == 0, f"expected string baseline to be ignored, got rc={rc}: {stderr}"


def test_v27_unknown_string_scenario_fails():
    # Only the baseline label may be a string; a malformed non-mutant string must
    # fail closed rather than being silently skipped.
    outcomes = [
        {"scenario": "NotAMutant", "summary": "Success"},
        v27_outcome("m1", "CaughtMutant"),
    ]
    rc, _, stderr = run_gate(make_v27_report(1, 1, 0, outcomes))
    assert rc != 0, f"expected unknown string scenario to fail, got rc={rc}"
    assert "must be an object" in stderr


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

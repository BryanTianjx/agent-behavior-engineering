#!/usr/bin/env python3
"""Unit tests for scripts/check_sbom_licenses.py (Issue #53, ABE-AUD-003 AUD3-F10).

The SBOM license gate must fail closed: a missing SBOM, a component without a
license expression, a license outside the allowlist, or an incomplete/expired
exception must each fail the gate instead of being reported as a successful check.
"""

import json
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "check_sbom_licenses.py"
ALLOWLIST = Path(__file__).resolve().parent.parent.parent / "config" / "sbom-license-allowlist.json"


def run_gate(sboms, exceptions=None, commit=None, expected_commit=None):
    """Run the SBOM license gate over a temporary SBOM directory."""
    with tempfile.TemporaryDirectory() as td:
        sbom_dir = Path(td) / "sbom"
        sbom_dir.mkdir(parents=True)
        for name, doc in (sboms or {}).items():
            if isinstance(doc, str):
                (sbom_dir / name).write_text(doc, encoding="utf-8")
            else:
                (sbom_dir / name).write_text(json.dumps(doc), encoding="utf-8")
        if commit is not None:
            (sbom_dir / ".sbom-commit").write_text(commit, encoding="utf-8")

        exc_path = Path(td) / "exceptions.json"
        exc_path.write_text(json.dumps(exceptions if exceptions is not None else []), encoding="utf-8")

        cmd = [sys.executable, str(SCRIPT),
               "--sbom-dir", str(sbom_dir),
               "--allowlist", str(ALLOWLIST),
               "--exceptions", str(exc_path)]
        if expected_commit is not None:
            cmd += ["--expected-commit", expected_commit]
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
        return proc.returncode, proc.stdout, proc.stderr


def sbom(components):
    return {"bomFormat": "CycloneDX", "specVersion": "1.5", "components": components}


def component(name, license_id="MIT"):
    comp = {"name": name, "version": "1.0.0"}
    if license_id is not None:
        comp["licenses"] = [{"license": {"id": license_id}}]
    return comp


def test_valid_sbom_passes():
    rc, stdout, stderr = run_gate({"a.cdx.json": sbom([component("serde", "MIT"), component("abe-core", "Apache-2.0")])})
    assert rc == 0, "expected pass, got rc=%s: %s" % (rc, stderr)
    assert "SBOM LICENSE GATE PASS" in stdout


def test_missing_license_expression_fails():
    rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])})
    assert rc != 0, "expected fail for a component without a license expression"
    assert "no license expression" in stderr


def test_disallowed_license_fails():
    rc, _, stderr = run_gate({"a.cdx.json": sbom([component("weird", "GPL-3.0-only")])})
    assert rc != 0, "expected fail for a license outside the allowlist"
    assert "not on the allowlist" in stderr


def test_missing_sbom_fails():
    rc, _, stderr = run_gate({})
    assert rc != 0, "expected fail when no SBOM input exists"
    assert "no SBOM" in stderr


def test_invalid_json_sbom_fails():
    rc, _, stderr = run_gate({"a.cdx.json": "{not json"})
    assert rc != 0, "expected fail for an unparsable SBOM"
    assert "not valid JSON" in stderr


def test_expired_exception_fails():
    exceptions = [{"scope": "mystery", "reason": "r", "owner": "o@example.com", "expiry": "2000-01-01T00:00:00Z"}]
    rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
    assert rc != 0, "expected fail for an expired exception"
    assert "expiry must be in the future" in stderr


def test_exception_missing_owner_fails():
    exceptions = [{"scope": "mystery", "reason": "r", "expiry": "2027-12-31T00:00:00Z"}]
    rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
    assert rc != 0, "expected fail for an exception without owner"
    assert "missing required field: owner" in stderr


def test_exception_missing_reason_fails():
    exceptions = [{"scope": "mystery", "owner": "o@example.com", "expiry": "2027-12-31T00:00:00Z"}]
    rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
    assert rc != 0, "expected fail for an exception without reason"
    assert "missing required field: reason" in stderr


def test_exception_missing_scope_fails():
    exceptions = [{"reason": "r", "owner": "o@example.com", "expiry": "2027-12-31T00:00:00Z"}]
    rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
    assert rc != 0, "expected fail for an exception without scope"
    assert "missing required field: scope" in stderr


def test_valid_exception_waives_missing_license():
    exceptions = [{"scope": "mystery", "reason": "reviewed", "owner": "o@example.com", "expiry": "2027-12-31T00:00:00Z"}]
    rc, stdout, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
    assert rc == 0, "expected pass with a valid exception, got rc=%s: %s" % (rc, stderr)


def test_commit_binding_mismatch_fails():
    rc, _, stderr = run_gate({"a.cdx.json": sbom([component("serde", "MIT")])},
                              commit="deadbeef", expected_commit="cafebabe")
    assert rc != 0, "expected fail when the SBOM set is bound to another commit"
    assert "commit binding mismatch" in stderr


def test_commit_binding_match_passes():
    rc, stdout, stderr = run_gate({"a.cdx.json": sbom([component("serde", "MIT")])},
                                   commit="cafebabe", expected_commit="cafebabe")
    assert rc == 0, "expected pass with a matching commit binding, got rc=%s: %s" % (rc, stderr)


def test_missing_commit_binding_fails():
    rc, _, stderr = run_gate({"a.cdx.json": sbom([component("serde", "MIT")])},
                              expected_commit="cafebabe")
    assert rc != 0, "expected fail when the SBOM set carries no commit binding"
    assert "commit binding file is missing" in stderr


def test_spdx_expression_with_allowed_alternatives_passes():
    comp = {"name": "winnow", "version": "1.0.0",
            "licenses": [{"license": {"id": "MIT OR Apache-2.0"}}]}
    rc, stdout, stderr = run_gate({"a.cdx.json": sbom([comp])})
    assert rc == 0, "expected pass for an allowed expression, got rc=%s: %s" % (rc, stderr)


def test_spdx_expression_with_disallowed_alternative_fails():
    comp = {"name": "winnow", "version": "1.0.0",
            "licenses": [{"license": {"id": "MIT OR GPL-3.0-only"}}]}
    rc, _, stderr = run_gate({"a.cdx.json": sbom([comp])})
    assert rc != 0, "expected fail when one alternative is not allowed"
    assert "not on the allowlist" in stderr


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

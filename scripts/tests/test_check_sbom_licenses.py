#!/usr/bin/env python3
"""Unit tests for scripts/check_sbom_licenses.py (Issue #53, ABE-AUD-003 AUD3-F10).

The SBOM license gate must fail closed: a missing SBOM, a component without a
license expression, a license outside the allowlist, an invalid CycloneDX 1.5
licenseChoice, or an incomplete/expired exception must each fail the gate instead
of being reported as a successful check.

Run with either:
    python3 scripts/tests/test_check_sbom_licenses.py
    python3 -m unittest discover -s scripts/tests -v
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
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

        cmd = [
            sys.executable,
            str(SCRIPT),
            "--sbom-dir",
            str(sbom_dir),
            "--allowlist",
            str(ALLOWLIST),
            "--exceptions",
            str(exc_path),
        ]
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


def exception(scope, license_id=None, expiry="2027-12-31T00:00:00Z"):
    entry = {
        "scope": scope,
        "reason": "reviewed exception",
        "owner": "o@example.com",
        "expiry": expiry,
    }
    if license_id is not None:
        entry["license"] = license_id
    return entry


def problem_line(stderr: str) -> str:
    """Extract the component problem line without the temporary SBOM path."""
    for line in stderr.splitlines():
        if "license choice(s) not on the allowlist" in line:
            return line.split(": component ", 1)[-1]
    return ""


class TestSbomLicenseGate(unittest.TestCase):
    def test_valid_sbom_passes(self):
        rc, stdout, stderr = run_gate(
            {"a.cdx.json": sbom([component("serde", "MIT"), component("abe-core", "Apache-2.0")])}
        )
        self.assertEqual(rc, 0, f"expected pass, got rc={rc}: {stderr}")
        self.assertIn("SBOM LICENSE GATE PASS", stdout)

    def test_missing_license_expression_fails(self):
        rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])})
        self.assertNotEqual(rc, 0, "expected fail for a component without a license expression")
        self.assertIn("no license expression", stderr)

    def test_disallowed_license_fails(self):
        rc, _, stderr = run_gate({"a.cdx.json": sbom([component("weird", "GPL-3.0-only")])})
        self.assertNotEqual(rc, 0, "expected fail for a license outside the allowlist")
        self.assertIn("not on the allowlist", stderr)

    def test_empty_component_list_fails(self):
        # An SBOM with an empty `components` array satisfies every per-component
        # rule vacuously. Before the zero-component guard the gate printed
        # "SBOM LICENSE GATE PASS: 1 SBOM file(s), 0 component(s) validated"
        # and exited 0 — an empty SBOM was accepted as a license-clean build.
        rc, stdout, stderr = run_gate({"a.cdx.json": sbom([])})
        self.assertNotEqual(rc, 0, "an SBOM with zero components must not pass the license gate")
        self.assertIn("zero components", stderr)
        self.assertNotIn("SBOM LICENSE GATE PASS", stdout)

    def test_empty_component_list_in_one_of_several_files_fails(self):
        # One empty SBOM in a set must not be carried by a healthy sibling.
        rc, _, stderr = run_gate({
            "a.cdx.json": sbom([component("serde", "MIT")]),
            "empty.cdx.json": sbom([]),
        })
        self.assertNotEqual(rc, 0, "an empty SBOM in the set must fail the license gate")
        self.assertIn("zero components", stderr)

    def test_missing_sbom_fails(self):
        rc, _, stderr = run_gate({})
        self.assertNotEqual(rc, 0, "expected fail when no SBOM input exists")
        self.assertIn("no SBOM", stderr)

    def test_invalid_json_sbom_fails(self):
        rc, _, stderr = run_gate({"a.cdx.json": "{not json"})
        self.assertNotEqual(rc, 0, "expected fail for an unparsable SBOM")
        self.assertIn("not valid JSON", stderr)

    def test_expired_exception_fails(self):
        exceptions = [exception("mystery", expiry="2000-01-01T00:00:00Z")]
        rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
        self.assertNotEqual(rc, 0, "expected fail for an expired exception")
        self.assertIn("expiry must be in the future", stderr)

    def test_exception_missing_owner_fails(self):
        exceptions = [{"scope": "mystery", "reason": "r", "expiry": "2027-12-31T00:00:00Z"}]
        rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
        self.assertNotEqual(rc, 0, "expected fail for an exception without owner")
        self.assertIn("missing required field: owner", stderr)

    def test_exception_missing_reason_fails(self):
        exceptions = [{"scope": "mystery", "owner": "o@example.com", "expiry": "2027-12-31T00:00:00Z"}]
        rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
        self.assertNotEqual(rc, 0, "expected fail for an exception without reason")
        self.assertIn("missing required field: reason", stderr)

    def test_exception_missing_scope_fails(self):
        exceptions = [{"reason": "r", "owner": "o@example.com", "expiry": "2027-12-31T00:00:00Z"}]
        rc, _, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
        self.assertNotEqual(rc, 0, "expected fail for an exception without scope")
        self.assertIn("missing required field: scope", stderr)

    def test_valid_exception_waives_missing_license(self):
        exceptions = [exception("mystery")]
        rc, stdout, stderr = run_gate({"a.cdx.json": sbom([component("mystery", None)])}, exceptions)
        self.assertEqual(rc, 0, f"expected pass with a valid exception, got rc={rc}: {stderr}")

    def test_commit_binding_mismatch_fails(self):
        rc, _, stderr = run_gate(
            {"a.cdx.json": sbom([component("serde", "MIT")])},
            commit="deadbeef",
            expected_commit="cafebabe",
        )
        self.assertNotEqual(rc, 0, "expected fail when the SBOM set is bound to another commit")
        self.assertIn("commit binding mismatch", stderr)

    def test_commit_binding_match_passes(self):
        rc, stdout, stderr = run_gate(
            {"a.cdx.json": sbom([component("serde", "MIT")])},
            commit="cafebabe",
            expected_commit="cafebabe",
        )
        self.assertEqual(rc, 0, f"expected pass with a matching commit binding, got rc={rc}: {stderr}")

    def test_missing_commit_binding_fails(self):
        rc, _, stderr = run_gate(
            {"a.cdx.json": sbom([component("serde", "MIT")])},
            expected_commit="cafebabe",
        )
        self.assertNotEqual(rc, 0, "expected fail when the SBOM set carries no commit binding")
        self.assertIn("commit binding file is missing", stderr)

    def test_spdx_expression_with_allowed_alternatives_passes(self):
        comp = {"name": "winnow", "version": "1.0.0", "licenses": [{"expression": "MIT OR Apache-2.0"}]}
        rc, stdout, stderr = run_gate({"a.cdx.json": sbom([comp])})
        self.assertEqual(rc, 0, f"expected pass for an allowed expression, got rc={rc}: {stderr}")

    def test_spdx_expression_with_disallowed_alternative_fails(self):
        comp = {"name": "winnow", "version": "1.0.0", "licenses": [{"expression": "MIT OR GPL-3.0-only"}]}
        rc, _, stderr = run_gate({"a.cdx.json": sbom([comp])})
        self.assertNotEqual(rc, 0, "expected fail when one alternative is not allowed")
        self.assertIn("not on the allowlist", stderr)

    def test_multiple_license_entries_both_orders_pass(self):
        forward = {"name": "multi", "version": "1.0.0", "licenses": [
            {"license": {"id": "MIT"}},
            {"license": {"id": "Apache-2.0"}},
        ]}
        reverse = {"name": "multi", "version": "1.0.0", "licenses": [
            {"license": {"id": "Apache-2.0"}},
            {"license": {"id": "MIT"}},
        ]}
        forward_ids = ["MIT", "Apache-2.0"]
        reverse_ids = ["Apache-2.0", "MIT"]
        for doc, ids in ((forward, forward_ids), (reverse, reverse_ids)):
            with self.subTest(licenses=ids):
                rc, stdout, stderr = run_gate({"a.cdx.json": sbom([doc])})
                self.assertEqual(rc, 0, f"expected pass, got rc={rc}: {stderr}")

    def test_multiple_license_entries_one_disallowed_fails_in_both_orders(self):
        forward = {"name": "multi", "version": "1.0.0", "licenses": [
            {"license": {"id": "MIT"}},
            {"license": {"id": "GPL-3.0-only"}},
        ]}
        reverse = {"name": "multi", "version": "1.0.0", "licenses": [
            {"license": {"id": "GPL-3.0-only"}},
            {"license": {"id": "MIT"}},
        ]}
        lines = []
        forward_ids = ["MIT", "GPL-3.0-only"]
        reverse_ids = ["GPL-3.0-only", "MIT"]
        for doc, ids in ((forward, forward_ids), (reverse, reverse_ids)):
            with self.subTest(licenses=ids):
                rc, _, stderr = run_gate({"a.cdx.json": sbom([doc])})
                self.assertNotEqual(rc, 0, "expected fail when one entry is disallowed")
                self.assertIn("GPL-3.0-only", stderr)
                lines.append(problem_line(stderr))
        self.assertEqual(lines[0], lines[1], "problem report must not depend on entry order")

    def test_multi_entry_exception_must_name_each_choice(self):
        doc = {"name": "multi", "version": "1.0.0", "licenses": [
            {"license": {"id": "MIT"}},
            {"license": {"id": "GPL-3.0-only"}},
        ]}
        # Broad component-scope exception: must NOT waive a multi-choice component.
        rc, _, stderr = run_gate(
            {"a.cdx.json": sbom([doc])},
            [exception("multi")],
        )
        self.assertNotEqual(rc, 0, "a broad component exception must not waive every multi-choice entry")
        self.assertIn("GPL-3.0-only", stderr)

        # Per-choice exception waives only GPL; MIT remains allowed.
        rc, stdout, stderr = run_gate(
            {"a.cdx.json": sbom([doc])},
            [exception("multi:GPL-3.0-only", "GPL-3.0-only")],
        )
        self.assertEqual(rc, 0, f"expected pass with a per-choice exception, got rc={rc}: {stderr}")

        # Exception for the wrong choice does not waive GPL.
        rc, _, stderr = run_gate(
            {"a.cdx.json": sbom([doc])},
            [exception("multi:Apache-2.0", "Apache-2.0")],
        )
        self.assertNotEqual(rc, 0, "an exception for a different choice must not waive GPL")
        self.assertIn("GPL-3.0-only", stderr)

        # Exception for a different component does not waive GPL.
        rc, _, stderr = run_gate(
            {"a.cdx.json": sbom([doc])},
            [exception("other:GPL-3.0-only", "GPL-3.0-only")],
        )
        self.assertNotEqual(rc, 0, "an exception for another component must not waive GPL")
        self.assertIn("GPL-3.0-only", stderr)

    def test_single_entry_component_scope_exception_still_waives(self):
        # Preserve the existing single-choice component-scope waiver.
        doc = {"name": "single", "version": "1.0.0", "licenses": [{"license": {"id": "GPL-3.0-only"}}]}
        rc, stdout, stderr = run_gate(
            {"a.cdx.json": sbom([doc])},
            [exception("single")],
        )
        self.assertEqual(rc, 0, f"expected pass for a single choice with a component-scope exception, got rc={rc}: {stderr}")

    def test_spdx_and_with_allowed_leaves_passes(self):
        cases = [
            "MIT AND Apache-2.0",
            "MIT AND (Apache-2.0 OR BSD-3-Clause)",
            "(MIT AND Apache-2.0) OR BSD-2-Clause",
        ]
        for expression in cases:
            with self.subTest(expression=expression):
                comp = {"name": "expr", "version": "1.0.0", "licenses": [{"expression": expression}]}
                rc, stdout, stderr = run_gate({"a.cdx.json": sbom([comp])})
                self.assertEqual(rc, 0, f"expected pass for {expression!r}, got rc={rc}: {stderr}")

    def test_spdx_or_with_disallowed_leaf_fails(self):
        cases = [
            "MIT OR GPL-3.0-only",
            "(MIT OR GPL-3.0-only) AND Apache-2.0",
            "MIT AND (Apache-2.0 OR GPL-3.0-only)",
        ]
        for expression in cases:
            with self.subTest(expression=expression):
                comp = {"name": "expr", "version": "1.0.0", "licenses": [{"expression": expression}]}
                rc, _, stderr = run_gate({"a.cdx.json": sbom([comp])})
                self.assertNotEqual(rc, 0, f"expected fail for {expression!r}")
                self.assertIn("GPL-3.0-only", stderr)

    def test_spdx_with_exception_allowed_and_disallowed(self):
        allowed = {"name": "expr", "version": "1.0.0", "licenses": [{"expression": "Apache-2.0 WITH LLVM-exception"}]}
        rc, stdout, stderr = run_gate({"a.cdx.json": sbom([allowed])})
        self.assertEqual(rc, 0, f"expected pass for an allowed WITH exception, got rc={rc}: {stderr}")

        disallowed = {"name": "expr", "version": "1.0.0", "licenses": [{"expression": "Apache-2.0 WITH GCC-exception"}]}
        rc, _, stderr = run_gate({"a.cdx.json": sbom([disallowed])})
        self.assertNotEqual(rc, 0, "expected fail for a WITH exception not on the allowlist")
        self.assertIn("GCC-exception", stderr)

    def test_license_name_without_id_passes(self):
        doc = {"name": "named", "version": "1.0.0", "licenses": [{"license": {"name": "MIT"}}]}
        rc, stdout, stderr = run_gate({"a.cdx.json": sbom([doc])})
        self.assertEqual(rc, 0, f"expected pass for a license name, got rc={rc}: {stderr}")

    def test_spdx_expression_exception_requires_exact_scope(self):
        expression = "MIT OR GPL-3.0-only"
        doc = {"name": "expr-exception", "version": "1.0.0", "licenses": [{"expression": expression}]}

        # Exact exception for the whole expression (scope + license) waives it.
        rc, stdout, stderr = run_gate(
            {"a.cdx.json": sbom([doc])},
            [exception(f"expr-exception:{expression}", expression)],
        )
        self.assertEqual(rc, 0, f"expected pass with an exact expression exception, got rc={rc}: {stderr}")

        # A leaf-scoped exception does not waive the whole expression.
        rc, _, stderr = run_gate(
            {"a.cdx.json": sbom([doc])},
            [exception("expr-exception:MIT", "MIT")],
        )
        self.assertNotEqual(rc, 0, "a leaf-scoped exception must not waive the expression")
        self.assertIn("GPL-3.0-only", stderr)

    def test_invalid_spdx_expression_fails(self):
        for expression in ("MIT AND", "MIT OR", "()", "MIT AND OR Apache-2.0"):
            with self.subTest(expression=expression):
                comp = {"name": "expr", "version": "1.0.0", "licenses": [{"expression": expression}]}
                rc, _, stderr = run_gate({"a.cdx.json": sbom([comp])})
                self.assertNotEqual(rc, 0, f"expected fail for invalid expression {expression!r}")
                self.assertIn("invalid SPDX license expression", stderr)

    def test_mixed_license_and_expression_entries_fail(self):
        doc = {"name": "mixed", "version": "1.0.0", "licenses": [
            {"license": {"id": "MIT"}},
            {"expression": "Apache-2.0"},
        ]}
        rc, _, stderr = run_gate({"a.cdx.json": sbom([doc])})
        self.assertNotEqual(rc, 0, "mixed license/expression entries must be rejected by the 1.5 schema")
        self.assertIn("invalid license declaration", stderr)

    def test_two_expression_entries_fail(self):
        doc = {"name": "twoexpr", "version": "1.0.0", "licenses": [
            {"expression": "MIT"},
            {"expression": "Apache-2.0"},
        ]}
        rc, _, stderr = run_gate({"a.cdx.json": sbom([doc])})
        self.assertNotEqual(rc, 0, "the expression form allows exactly one entry")
        self.assertIn("invalid license declaration", stderr)

    def test_empty_or_malformed_licenses_fail(self):
        cases = [
            {"name": "empty", "version": "1.0.0", "licenses": []},
            {"name": "object", "version": "1.0.0", "licenses": {"id": "MIT"}},
            {"name": "entry-string", "version": "1.0.0", "licenses": ["MIT"]},
            {"name": "entry-both", "version": "1.0.0", "licenses": [{"license": {"id": "MIT"}, "expression": "MIT"}]},
            {"name": "entry-neither", "version": "1.0.0", "licenses": [{}]},
            {"name": "license-no-id", "version": "1.0.0", "licenses": [{"license": {}}]},
        ]
        for doc in cases:
            with self.subTest(component=doc["name"]):
                rc, _, stderr = run_gate({"a.cdx.json": sbom([doc])})
                self.assertNotEqual(rc, 0, f"expected fail for malformed licenses in {doc['name']}")
                self.assertIn("invalid license declaration", stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
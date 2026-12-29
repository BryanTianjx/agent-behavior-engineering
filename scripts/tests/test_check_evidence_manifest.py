#!/usr/bin/env python3
"""Unit tests for scripts/check_evidence_manifest.py (ABE-AUD-007 finding ABE-N09).

The evidence manifest gate must fail closed. A manifest is only useful when a
consumer can recompute every digest it declares, so each of the following
must fail the gate instead of being reported as a successful check:

  * a digest that is still a placeholder (PLACEHOLDER_*, TBD, PENDING, ...);
  * a digest that is not a 64-hex lowercase SHA-256;
  * an artifact registry entry (a member of a "products" / "artifacts" list)
    with no digest at all;
  * a digest that does not match the file content;
  * a digest that matches the working tree but not the committed blob;
  * a path that does not resolve to a file in the repository;
  * a manifest that is not valid JSON;
  * a repository that carries no manifest at all.

Run with either:
    python3 scripts/tests/test_check_evidence_manifest.py
    python3 -m unittest discover -s scripts/tests -v
"""

from __future__ import annotations

import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "check_evidence_manifest.py"


def run_gate(repo_root: Path, *extra: str) -> subprocess.CompletedProcess:
    cmd = [sys.executable, str(SCRIPT), "--repo-root", str(repo_root), *extra]
    return subprocess.run(cmd, capture_output=True, text=True, timeout=60)


def git(repo_root: Path, *args: str) -> None:
    subprocess.run(
        [
            "git",
            "-c",
            "user.email=gate@example.invalid",
            "-c",
            "user.name=Evidence Manifest Gate",
            "-c",
            "commit.gpgsign=false",
            *args,
        ],
        cwd=repo_root,
        check=True,
        capture_output=True,
        text=True,
        timeout=60,
    )


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class EvidenceManifestGateTests(unittest.TestCase):
    """The gate accepts a truthful manifest and rejects every broken variant."""

    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self._tmp.name)
        self.evidence = self.repo / "evidence"
        self.evidence.mkdir()
        git(self.repo, "init", "-q")
        git(self.repo, "config", "user.email", "gate@example.invalid")
        git(self.repo, "config", "user.name", "Evidence Manifest Gate")

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def write_product(self, name: str = "artifact.txt", content: bytes = b"artifact bytes\n") -> Path:
        path = self.evidence / name
        path.write_bytes(content)
        git(self.repo, "add", str(path.relative_to(self.repo)))
        git(self.repo, "commit", "-q", "-m", "add product")
        return path

    def write_manifest(self, manifest: dict) -> Path:
        path = self.evidence / "manifest.json"
        path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        git(self.repo, "add", str(path.relative_to(self.repo)))
        git(self.repo, "commit", "-q", "-m", "add manifest")
        return path

    def truthful_manifest(self, product: Path) -> dict:
        return {
            "schema": "abe.evidence-manifest/v1",
            "products": [
                {
                    "name": product.name,
                    "path": f"evidence/{product.name}",
                    "sha256": sha256(product.read_bytes()),
                }
            ],
        }

    def test_truthful_manifest_passes(self) -> None:
        product = self.write_product()
        self.write_manifest(self.truthful_manifest(product))

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("EVIDENCE-MANIFEST PASS", proc.stdout)

    def test_placeholder_digest_fails(self) -> None:
        product = self.write_product()
        manifest = self.truthful_manifest(product)
        manifest["products"][0]["sha256"] = "PLACEHOLDER_PENDING_GIT_BLOB_HASH"
        self.write_manifest(manifest)

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("placeholder", proc.stderr)

    def test_tbd_digest_fails(self) -> None:
        product = self.write_product()
        manifest = self.truthful_manifest(product)
        manifest["products"][0]["sha256"] = "TBD"
        self.write_manifest(manifest)

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("placeholder", proc.stderr)

    def test_non_hex_digest_fails(self) -> None:
        product = self.write_product()
        manifest = self.truthful_manifest(product)
        manifest["products"][0]["sha256"] = "not-a-digest"
        self.write_manifest(manifest)

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("64-hex", proc.stderr)

    def test_registry_entry_without_digest_fails(self) -> None:
        product = self.write_product()
        manifest = self.truthful_manifest(product)
        del manifest["products"][0]["sha256"]
        self.write_manifest(manifest)

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("no digest field", proc.stderr)

    def test_digest_mismatch_fails(self) -> None:
        product = self.write_product()
        manifest = self.truthful_manifest(product)
        manifest["products"][0]["sha256"] = "0" * 64
        self.write_manifest(manifest)

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("does not match the file content", proc.stderr)

    def test_working_tree_change_after_commit_fails(self) -> None:
        """The manifest describes the committed blob, not the working tree."""
        product = self.write_product()
        self.write_manifest(self.truthful_manifest(product))
        product.write_bytes(b"tampered after commit\n")

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("does not match the file content", proc.stderr)

    def test_missing_path_fails(self) -> None:
        product = self.write_product()
        manifest = self.truthful_manifest(product)
        manifest["products"][0]["path"] = "evidence/does-not-exist.txt"
        self.write_manifest(manifest)

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("does not resolve to a file", proc.stderr)

    def test_malformed_manifest_fails(self) -> None:
        path = self.evidence / "manifest.json"
        path.write_text("{ not json", encoding="utf-8")
        git(self.repo, "add", str(path.relative_to(self.repo)))
        git(self.repo, "commit", "-q", "-m", "broken manifest")

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("not valid JSON", proc.stderr)

    def test_repository_without_manifest_fails(self) -> None:
        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 1, proc.stdout)
        self.assertIn("no evidence manifest found", proc.stderr)

    def test_artifact_registry_entry_is_verified(self) -> None:
        """An "artifacts" list is verified exactly like a "products" list."""
        product = self.write_product()
        manifest = {
            "schema": "abe.evidence-manifest/v1",
            "artifacts": [
                {
                    "path": f"evidence/{product.name}",
                    "sha256": sha256(product.read_bytes()),
                }
            ],
        }
        self.write_manifest(manifest)

        proc = run_gate(self.repo)

        self.assertEqual(proc.returncode, 0, proc.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)

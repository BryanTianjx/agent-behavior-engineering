#!/usr/bin/env python3
"""Regression tests for `tools/scripts/install-tool.sh` and the tool locks.

ABE-AUD-005 #F09 (QA-001 / QA-004 / QA-007).  The installer must fail closed:

  * no checksum pinned (null or empty)  -> rc 3, and the downloaded bytes are
    REMOVED: `tools/<tool>/artifacts/` must stay empty (the old code `mv`'d the
    `.part` file into the install path before exiting 3, leaving an unverified
    JAR that any caller could execute);
  * digest mismatch                     -> rc 4, artifacts empty, no `.part`;
  * malformed JSON                      -> rc 5 (documented contract; QA-007);
  * unsupported checksum algorithm      -> rc 5;
  * missing `artifact.name`             -> rc 5;
  * a valid SHA-256 lock                -> rc 0 and the verified artifact present.

On any checksum failure (rc 3/4/unsupported algorithm) a pre-existing JAR in
`artifacts/` is quarantined to a temp directory outside `artifacts/`, so the
install directory is empty even when the sandbox already contained a stale
install from an earlier run.

Both tool locks must carry a 64-hex SHA-256 value (the TLA lock was SHA-1 and
the Alloy lock had `value: null`).
"""

from __future__ import annotations

import hashlib
import json
import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
SCRIPT = REPO_ROOT / "tools" / "scripts" / "install-tool.sh"
TLA_LOCK = REPO_ROOT / "tools" / "tla" / "tool.lock.json"
ALLOY_LOCK = REPO_ROOT / "tools" / "alloy" / "tool.lock.json"

TLA_SHA = "936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88"
ALLOY_SHA = "6b8c1cb5bc93bedfc7c61435c4e1ab6e688a242dc702a394628d9a9801edb78d"
TLA_SHA1 = "bee4a54f3ee3d4afc347c3240ec2d9e93b075104"


def _load_lock(path: pathlib.Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def _copy_installer(sandbox: pathlib.Path) -> None:
    """Copy the installer so it resolves a throw-away repo root."""
    target = sandbox / "tools" / "scripts"
    target.mkdir(parents=True, exist_ok=True)
    shutil.copy2(SCRIPT, target / "install-tool.sh")


def _write_lock(sandbox: pathlib.Path, tool: str, lock: dict) -> None:
    tool_dir = sandbox / "tools" / tool
    tool_dir.mkdir(parents=True, exist_ok=True)
    (tool_dir / "tool.lock.json").write_text(json.dumps(lock, indent=2) + "\n", encoding="utf-8")


def _fixture_jar(sandbox: pathlib.Path, name: str, payload: bytes) -> pathlib.Path:
    jar = sandbox / "downloads" / name
    jar.parent.mkdir(parents=True, exist_ok=True)
    jar.write_bytes(payload)
    return jar


def _installer_run(
    sandbox: pathlib.Path,
    tool: str,
    timeout: int = 120,
    env_extra: dict[str, str] | None = None,
) -> subprocess.CompletedProcess:
    """Run the sandbox copy of the installer so it installs into the sandbox."""
    installer = sandbox / "tools" / "scripts" / "install-tool.sh"
    env = dict(os.environ)
    if env_extra:
        env.update(env_extra)
    return subprocess.run(
        ["bash", str(installer), tool],
        cwd=sandbox,
        check=False,
        capture_output=True,
        text=True,
        timeout=timeout,
        env=env,
    )


def _artifacts(sandbox: pathlib.Path, tool: str) -> list[pathlib.Path]:
    artifacts = sandbox / "tools" / tool / "artifacts"
    if not artifacts.is_dir():
        return []
    return sorted(p for p in artifacts.iterdir() if p.is_file())


def _sandbox_with_fixture(tmp: pathlib.Path, tool: str, lock: dict, payload: bytes) -> pathlib.Path:
    _copy_installer(tmp)
    jar = _fixture_jar(tmp, f"{tool}-fixture.jar", payload)
    lock = json.loads(json.dumps(lock))  # deep copy
    lock["artifact"]["url"] = jar.resolve().as_uri()
    _write_lock(tmp, tool, lock)
    return tmp


def _pre_populate_artifacts(
    sandbox: pathlib.Path, tool: str, artifact_name: str, payload: bytes
) -> pathlib.Path:
    """Leave a stale JAR in the install directory, simulating an earlier install."""
    artifacts = sandbox / "tools" / tool / "artifacts"
    artifacts.mkdir(parents=True, exist_ok=True)
    target = artifacts / artifact_name
    target.write_bytes(payload)
    return target


class InstallerChecksumFailClosedTests(unittest.TestCase):
    """The installer must never place an unverified/downloaded-but-unmatched file."""

    def test_null_checksum_exits_3_and_leaves_artifacts_empty(self) -> None:
        """QA-001 regression: the old code installed the JAR before exit 3."""
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            lock = _load_lock(ALLOY_LOCK)
            lock["artifact"]["checksum"]["value"] = None
            _sandbox_with_fixture(tmp, "alloy", lock, b"alloy-bytes-that-must-not-install\n")

            proc = _installer_run(tmp, "alloy")

            self.assertEqual(proc.returncode, 3, proc.stderr)
            self.assertIn("NOT trusted", proc.stderr)
            self.assertIn("observed sha256:", proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [], "unverified artifact left in the install directory")
            self.assertEqual(list((tmp / "tools" / "alloy" / "artifacts").glob("*.part")), [])

    def test_empty_checksum_string_exits_3_and_leaves_artifacts_empty(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            lock = _load_lock(ALLOY_LOCK)
            lock["artifact"]["checksum"]["value"] = ""
            _sandbox_with_fixture(tmp, "alloy", lock, b"alloy-bytes-that-must-not-install\n")

            proc = _installer_run(tmp, "alloy")

            self.assertEqual(proc.returncode, 3, proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [])

    def test_wrong_sha256_exits_4_and_leaves_artifacts_empty(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            lock = _load_lock(ALLOY_LOCK)
            lock["artifact"]["checksum"]["value"] = "0" * 64
            _sandbox_with_fixture(tmp, "alloy", lock, b"alloy-bytes-that-does-not-match\n")

            proc = _installer_run(tmp, "alloy")

            self.assertEqual(proc.returncode, 4, proc.stderr)
            self.assertIn("sha256 mismatch", proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [])
            self.assertEqual(list((tmp / "tools" / "alloy" / "artifacts").glob("*.part")), [])

    def test_wrong_sha1_exits_4_and_leaves_artifacts_empty(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            lock = _load_lock(TLA_LOCK)
            lock["artifact"]["checksum"]["algorithm"] = "sha1"
            lock["artifact"]["checksum"]["value"] = "0" * 40
            _sandbox_with_fixture(tmp, "tla", lock, b"tla-bytes-that-do-not-match\n")

            proc = _installer_run(tmp, "tla")

            self.assertEqual(proc.returncode, 4, proc.stderr)
            self.assertIn("sha1 mismatch", proc.stderr)
            self.assertEqual(_artifacts(tmp, "tla"), [])

    def test_null_checksum_with_pre_existing_artifact_is_quarantined(self) -> None:
        """QA follow-up: a stale JAR must not survive an unpinned checksum."""
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            (tmp / "tmp").mkdir()
            stale = b"pre-existing-jar-that-must-not-be-executable\n"
            lock = _load_lock(ALLOY_LOCK)
            lock["artifact"]["checksum"]["value"] = None
            _sandbox_with_fixture(tmp, "alloy", lock, b"downloaded-bytes-that-must-not-install\n")
            artifact_name = lock["artifact"]["name"]
            _pre_populate_artifacts(tmp, "alloy", artifact_name, stale)

            proc = _installer_run(tmp, "alloy", env_extra={"TMPDIR": str(tmp / "tmp")})

            self.assertEqual(proc.returncode, 3, proc.stderr)
            self.assertIn("NOT trusted", proc.stderr)
            self.assertIn("contains no installed artifact", proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [], "stale artifact left in the install directory")
            self.assertEqual(list((tmp / "tools" / "alloy" / "artifacts").glob("*.part")), [])
            quarantined = list((tmp / "tmp").rglob(artifact_name))
            self.assertEqual(len(quarantined), 1, "pre-existing artifact was not quarantined")
            self.assertEqual(quarantined[0].read_bytes(), stale)

    def test_empty_checksum_with_pre_existing_artifact_is_quarantined(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            (tmp / "tmp").mkdir()
            stale = b"pre-existing-jar-that-must-not-be-executable\n"
            lock = _load_lock(ALLOY_LOCK)
            lock["artifact"]["checksum"]["value"] = ""
            _sandbox_with_fixture(tmp, "alloy", lock, b"downloaded-bytes-that-must-not-install\n")
            artifact_name = lock["artifact"]["name"]
            _pre_populate_artifacts(tmp, "alloy", artifact_name, stale)

            proc = _installer_run(tmp, "alloy", env_extra={"TMPDIR": str(tmp / "tmp")})

            self.assertEqual(proc.returncode, 3, proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [])
            quarantined = list((tmp / "tmp").rglob(artifact_name))
            self.assertEqual(len(quarantined), 1)
            self.assertEqual(quarantined[0].read_bytes(), stale)

    def test_wrong_sha256_with_pre_existing_artifact_is_quarantined(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            (tmp / "tmp").mkdir()
            stale = b"pre-existing-jar-that-must-not-be-executable\n"
            lock = _load_lock(ALLOY_LOCK)
            lock["artifact"]["checksum"]["value"] = "0" * 64
            _sandbox_with_fixture(tmp, "alloy", lock, b"downloaded-bytes-that-do-not-match\n")
            artifact_name = lock["artifact"]["name"]
            _pre_populate_artifacts(tmp, "alloy", artifact_name, stale)

            proc = _installer_run(tmp, "alloy", env_extra={"TMPDIR": str(tmp / "tmp")})

            self.assertEqual(proc.returncode, 4, proc.stderr)
            self.assertIn("sha256 mismatch", proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [], "stale artifact left in the install directory")
            self.assertEqual(list((tmp / "tools" / "alloy" / "artifacts").glob("*.part")), [])
            quarantined = list((tmp / "tmp").rglob(artifact_name))
            self.assertEqual(len(quarantined), 1)
            self.assertEqual(quarantined[0].read_bytes(), stale)

    def test_unsupported_algorithm_with_pre_existing_artifact_is_quarantined(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            (tmp / "tmp").mkdir()
            stale = b"pre-existing-jar-that-must-not-be-executable\n"
            lock = _load_lock(ALLOY_LOCK)
            lock["artifact"]["checksum"]["algorithm"] = "md5"
            lock["artifact"]["checksum"]["value"] = hashlib.md5(b"whatever").hexdigest()
            _sandbox_with_fixture(tmp, "alloy", lock, b"alloy-bytes\n")
            artifact_name = lock["artifact"]["name"]
            _pre_populate_artifacts(tmp, "alloy", artifact_name, stale)

            proc = _installer_run(tmp, "alloy", env_extra={"TMPDIR": str(tmp / "tmp")})

            self.assertEqual(proc.returncode, 5, proc.stderr)
            self.assertIn("unsupported checksum algorithm 'md5'", proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [])
            self.assertEqual(list((tmp / "tools" / "alloy" / "artifacts").glob("*.part")), [])
            quarantined = list((tmp / "tmp").rglob(artifact_name))
            self.assertEqual(len(quarantined), 1)
            self.assertEqual(quarantined[0].read_bytes(), stale)

    def test_malformed_json_exits_5(self) -> None:
        """QA-007: the documented exit code for an unparseable lock is 5."""
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            _copy_installer(tmp)
            tool_dir = tmp / "tools" / "alloy"
            tool_dir.mkdir(parents=True)
            (tool_dir / "tool.lock.json").write_text('{"artifact": {"name": ', encoding="utf-8")

            proc = _installer_run(tmp, "alloy")

            self.assertEqual(proc.returncode, 5, proc.stderr)
            self.assertIn("not valid JSON", proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [])

    def test_unsupported_algorithm_exits_5(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            lock = _load_lock(ALLOY_LOCK)
            lock["artifact"]["checksum"]["algorithm"] = "md5"
            lock["artifact"]["checksum"]["value"] = hashlib.md5(b"whatever").hexdigest()
            _sandbox_with_fixture(tmp, "alloy", lock, b"alloy-bytes\n")

            proc = _installer_run(tmp, "alloy")

            self.assertEqual(proc.returncode, 5, proc.stderr)
            self.assertIn("unsupported checksum algorithm 'md5'", proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [])

    def test_missing_artifact_name_exits_5(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            lock = _load_lock(ALLOY_LOCK)
            del lock["artifact"]["name"]
            _sandbox_with_fixture(tmp, "alloy", lock, b"alloy-bytes\n")

            proc = _installer_run(tmp, "alloy")

            self.assertEqual(proc.returncode, 5, proc.stderr)
            self.assertIn("registers no downloadable artifact", proc.stderr)
            self.assertEqual(_artifacts(tmp, "alloy"), [])


class InstallerSuccessPathTests(unittest.TestCase):
    def test_sha256_lock_installs_verified_artifact(self) -> None:
        payload = b"fake-alloy-artifact-for-installer-test\n"
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            lock = _load_lock(ALLOY_LOCK)
            lock["artifact"]["checksum"]["value"] = hashlib.sha256(payload).hexdigest()
            _sandbox_with_fixture(tmp, "alloy", lock, payload)

            proc = _installer_run(tmp, "alloy")

            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("verified (sha256", proc.stdout)
            artifacts = _artifacts(tmp, "alloy")
            self.assertEqual(len(artifacts), 1)
            self.assertEqual(artifacts[0].read_bytes(), payload)
            self.assertEqual(list((tmp / "tools" / "alloy" / "artifacts").glob("*.part")), [])

    def test_sha1_lock_is_still_supported_for_backward_compatibility(self) -> None:
        payload = b"fake-tla-artifact-for-installer-test\n"
        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            lock = _load_lock(TLA_LOCK)
            lock["artifact"]["checksum"]["algorithm"] = "sha1"
            lock["artifact"]["checksum"]["value"] = hashlib.sha1(payload).hexdigest()
            _sandbox_with_fixture(tmp, "tla", lock, payload)

            proc = _installer_run(tmp, "tla")

            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertEqual(_artifacts(tmp, "tla")[0].read_bytes(), payload)

    def test_real_alloy_lock_installs_verified_artifact(self) -> None:
        """End-to-end with the real lock and the official v6.2.0 JAR.

        The download is skipped only when the machine has no network access; the
        digest assertion runs before the installer is invoked.
        """
        lock = _load_lock(ALLOY_LOCK)
        self.assertEqual(lock["artifact"]["checksum"]["algorithm"], "sha256")
        self.assertEqual(lock["artifact"]["checksum"]["value"], ALLOY_SHA)

        with tempfile.TemporaryDirectory() as td:
            tmp = pathlib.Path(td)
            jar = tmp / "org.alloytools.alloy.dist.jar"
            download = subprocess.run(
                ["curl", "-fsSL", "--max-time", "300", "-o", str(jar), lock["artifact"]["url"]],
                check=False,
                capture_output=True,
                text=True,
                timeout=320,
            )
            if download.returncode != 0:
                self.skipTest(f"cannot download the official Alloy release: {download.stderr.strip()}")

            self.assertEqual(hashlib.sha256(jar.read_bytes()).hexdigest(), ALLOY_SHA)

            _copy_installer(tmp)
            # Same lock, same pinned digest; only the URL is redirected to the
            # already-downloaded bytes so the test does not download twice.
            lock["artifact"]["url"] = jar.resolve().as_uri()
            _write_lock(tmp, "alloy", lock)

            proc = _installer_run(tmp, "alloy", timeout=300)

            self.assertEqual(proc.returncode, 0, proc.stderr)
            artifacts = _artifacts(tmp, "alloy")
            self.assertEqual(len(artifacts), 1)
            self.assertEqual(artifacts[0].read_bytes(), jar.read_bytes())
            self.assertEqual(artifacts[0].stat().st_size, jar.stat().st_size)


class ToolLockStaticTests(unittest.TestCase):
    def test_both_locks_carry_sha256_with_64_hex_values(self) -> None:
        for path, expected in ((ALLOY_LOCK, ALLOY_SHA), (TLA_LOCK, TLA_SHA)):
            with self.subTest(lock=str(path)):
                lock = _load_lock(path)
                checksum = lock["artifact"]["checksum"]
                self.assertEqual(checksum["algorithm"], "sha256", f"{path} is not SHA-256 pinned")
                self.assertRegex(checksum["value"], r"^[0-9a-f]{64}$", f"{path} checksum is not 64-hex SHA-256")
                self.assertEqual(checksum["value"], expected, f"{path} digest does not match the real artifact")
                self.assertTrue(checksum.get("source"), f"{path} checksum source is missing")

    def test_tla_lock_no_longer_uses_sha1_as_pinned_algorithm(self) -> None:
        checksum = _load_lock(TLA_LOCK)["artifact"]["checksum"]
        self.assertEqual(checksum["algorithm"], "sha256")
        self.assertNotEqual(checksum["value"], TLA_SHA1)
        self.assertNotIn(TLA_SHA1, checksum["value"])

    def test_null_checksum_branch_does_not_install(self) -> None:
        """Static guard against reintroducing the `mv` before the null exit 3."""
        script = SCRIPT.read_text(encoding="utf-8")
        block = script.split('if [[ -z "$checksum_value" ]]; then', 1)[1].split("\nfi", 1)[0]
        self.assertNotIn('mv "$target.part" "$target"', block)
        self.assertNotIn('mv "$target"', block)
        self.assertIn('rm -f "$target.part"', block)
        self.assertIn('quarantine_artifact "$target"', block)

    def test_all_checksum_failure_branches_quarantine_target(self) -> None:
        """rc 3, rc 4 and the unsupported-algorithm rc 5 all purge the install path."""
        script = SCRIPT.read_text(encoding="utf-8")
        self.assertEqual(script.count('quarantine_artifact "$target"'), 3)


if __name__ == "__main__":
    unittest.main(verbosity=2)
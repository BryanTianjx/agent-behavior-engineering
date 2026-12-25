#!/usr/bin/env python3
"""Negative tests for the deep quality gates (Issue #45, AUD3-F02, Issue #116).

The workflow-level fixes for #45 removed the `|| true` wrappers, so the
workflow source no longer swallows failures. But a workflow that *reads* as
fail-closed is only worth as much as the evidence that it actually fails
closed: a gate that keeps swallowing an error after a future edit would look
identical in the YAML while behaving differently in a run.

This module re-performs the three failure injections the audit requires,
against the real tools rather than against a stand-in, by driving the shared
helpers in `scripts/deep_gate_injection.py`:

  A. forced tool installation failure  -> `cargo install <tool> --version <invalid>`
  B. nonexistent fuzz target           -> `cargo +nightly fuzz build <nonexistent>`
  C. failing property assertion        -> `cargo test` on an injected failing test

The same injections run inside the CI job that owns each tool; this suite is
the local/regression counterpart that proves the helpers themselves still
detect a swallowed failure. It is wired into the `gate-self-tests` job
(Issue #116), so the injections are exercised in CI instead of being dead
code.

A case whose tool is unavailable is reported as NOT RUN, never as a pass: an
unrunnable injection proves nothing about the gate. CI passes
`--require-all`, which turns a NOT RUN case into a failure — a skipped
injection must never be read as a successful one.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(REPO_ROOT / "scripts"))

import deep_gate_injection as injection  # noqa: E402

REAL_FUZZ_TARGETS = {"msc_parser", "sdl_parser", "bpmn_parser", "ir_parser"}


def _cargo_fuzz_available() -> tuple[bool, str]:
    """Whether the fuzz injection can actually run here.

    Case B spawns `cargo +nightly fuzz build <nonexistent>`: it needs both the
    `cargo-fuzz` binary and a nightly toolchain. Without them the injection
    cannot prove anything, so the case is reported as NOT RUN instead of being
    failed (or, worse, passed).
    """
    if shutil.which("cargo-fuzz") is None and shutil.which("cargo-fuzz.exe") is None:
        return False, "the cargo-fuzz binary is not installed"
    try:
        proc = subprocess.run(
            ["cargo", "+nightly", "--version"],
            capture_output=True,
            text=True,
            timeout=300,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        return False, f"the nightly toolchain could not be probed: {exc}"
    if proc.returncode != 0:
        return False, "the nightly toolchain is not installed"
    return True, ""


# The capability each injection needs before it can prove anything.
CASE_CAPABILITIES = {
    "test_case_a_forced_tool_installation_failure_fails": (True, ""),
    "test_case_b_nonexistent_fuzz_target_fails": _cargo_fuzz_available(),
    "test_case_c_failing_property_assertion_fails": (True, ""),
}


def test_case_a_forced_tool_installation_failure_fails():
    rc = injection.assert_tool_installation_failure_fails("cargo-fuzz")
    assert rc == 0, "case A: a forced tool installation failure must be detected"


def test_case_b_nonexistent_fuzz_target_fails():
    rc = injection.assert_nonexistent_fuzz_target_fails()
    assert rc == 0, "case B: a nonexistent fuzz target must be detected"


def test_case_c_failing_property_assertion_fails():
    rc = injection.assert_failing_property_test_fails()
    assert rc == 0, "case C: a failing property assertion must be detected"


def test_fuzz_targets_actually_exist():
    """Guards case B: the "nonexistent" target must really be absent, and the
    four production targets must really be declared. A typo in
    NONEXISTENT_FUZZ_TARGET would otherwise make case B pass for the wrong
    reason."""
    manifest = (REPO_ROOT / "fuzz" / "Cargo.toml").read_text(encoding="utf-8")
    for target in REAL_FUZZ_TARGETS:
        assert f'name = "{target}"' in manifest, f"fuzz target {target} is not declared"
    assert f'name = "{injection.NONEXISTENT_FUZZ_TARGET}"' not in manifest, (
        "the nonexistent fuzz target must not be declared"
    )


def main() -> int:
    # CI must not accept a skipped injection as a successful one.
    require_all = "--require-all" in sys.argv[1:]
    failures = []
    not_run = []
    for name, fn in sorted(globals().items()):
        if not name.startswith("test_") or not callable(fn):
            continue
        available, reason = CASE_CAPABILITIES.get(name, (True, ""))
        if not available:
            not_run.append((name, reason))
            print(f"NOT RUN {name}: {reason}")
            continue
        try:
            fn()
            print(f"PASS {name}")
        except AssertionError as exc:
            failures.append((name, str(exc)))
            print(f"FAIL {name}: {exc}")
    if failures:
        print(f"\n{len(failures)} negative case(s) failed", file=sys.stderr)
        return 1
    if not_run:
        print(
            f"\n{len(not_run)} negative case(s) were NOT RUN — an unrunnable "
            "injection proves nothing about the gate:",
            file=sys.stderr,
        )
        for name, reason in not_run:
            print(f"  NOT RUN {name}: {reason}", file=sys.stderr)
        if require_all:
            print(
                "--require-all: every deep-gate injection must actually run; "
                "install the missing tool and re-run",
                file=sys.stderr,
            )
            return 1
        return 0
    print("\nall deep-gate negative cases behaved as required")
    return 0


if __name__ == "__main__":
    sys.exit(main())

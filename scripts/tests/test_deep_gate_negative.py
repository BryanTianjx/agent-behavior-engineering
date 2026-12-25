#!/usr/bin/env python3
"""Negative tests for the deep quality gates (Issue #45, AUD3-F02).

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
detect a swallowed failure.

A case whose tool is unavailable is reported as NOT RUN, never as a pass: an
unrunnable injection proves nothing about the gate.
"""

from __future__ import annotations

import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(REPO_ROOT / "scripts"))

import deep_gate_injection as injection  # noqa: E402

REAL_FUZZ_TARGETS = {"msc_parser", "sdl_parser", "bpmn_parser", "ir_parser"}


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
    failures = []
    for name, fn in sorted(globals().items()):
        if not name.startswith("test_") or not callable(fn):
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
    print("\nall deep-gate negative cases behaved as required")
    return 0


if __name__ == "__main__":
    sys.exit(main())

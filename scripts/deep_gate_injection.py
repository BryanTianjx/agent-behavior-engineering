#!/usr/bin/env python3
"""Failure-injection helpers for the deep quality gates (Issue #45, AUD3-F02).

Each function performs one audit-required failure injection against the real
tool and returns the observed exit status. The caller — the CI job that owns
the tool — asserts that the exit status is non-zero.

Keeping the injection in the job that owns the tool matters: a `cargo install`
failure proves nothing in a job that never installs the tool, and a
`cargo-fuzz` failure proves nothing in a job without a nightly toolchain. The
audit asks that "each case must fail the corresponding job", so each case is
asserted in its own job.

The helpers print a machine-readable verdict on stdout so the CI log shows
what was injected and what came back.
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

INVALID_TOOL_VERSION = "not-a-version"
NONEXISTENT_FUZZ_TARGET = "definitely_not_a_fuzz_target"


def _run(cmd: list[str], timeout: int) -> tuple[int, str]:
    proc = subprocess.run(
        cmd,
        capture_output=True,
        text=True,
        timeout=timeout,
        cwd=REPO_ROOT,
    )
    return proc.returncode, (proc.stdout or "") + "\n" + (proc.stderr or "")


def assert_tool_installation_failure_fails(tool: str, timeout: int = 600) -> int:
    """Force `cargo install <tool>` to fail and require a non-zero exit.

    An unresolvable version makes cargo reject the request before it touches
    the network, so this is fast and deterministic.
    """
    rc, output = _run(["cargo", "install", tool, "--version", INVALID_TOOL_VERSION], timeout)
    print(f"injected: cargo install {tool} --version {INVALID_TOOL_VERSION}")
    print(f"observed exit: {rc}")
    if rc == 0:
        print(
            f"FAIL: a forced {tool} installation failure exited 0 — the job "
            "would stay green on a broken tool installation",
            file=sys.stderr,
        )
        return 1
    print(f"PASS: the forced {tool} installation failure exited {rc}")
    return 0


def assert_nonexistent_fuzz_target_fails(timeout: int = 900) -> int:
    """Build a fuzz target that does not exist and require a non-zero exit."""
    rc, output = _run(
        ["cargo", "+nightly", "fuzz", "build", NONEXISTENT_FUZZ_TARGET, "--release"],
        timeout,
    )
    print(f"injected: cargo +nightly fuzz build {NONEXISTENT_FUZZ_TARGET}")
    print(f"observed exit: {rc}")
    if rc == 0:
        print(
            "FAIL: building a nonexistent fuzz target exited 0 — the fuzz job "
            "would stay green without ever fuzzing anything",
            file=sys.stderr,
        )
        return 1
    if NONEXISTENT_FUZZ_TARGET not in output:
        print(
            "FAIL: the failure output does not name the nonexistent target",
            file=sys.stderr,
        )
        return 1
    print(f"PASS: the nonexistent fuzz target failed with exit {rc}")
    return 0


def assert_failing_property_test_fails(
    package: str = "abe-core",
    test_name: str = "__negtest_injected_failing_property",
    timeout: int = 900,
) -> int:
    """Inject a deliberately failing test and require a non-zero exit.

    The failing test is written into the package's `tests/` directory, run,
    and removed again — the same injection the CI job performs.
    """
    test_dir = REPO_ROOT / "crates" / package / "tests"
    test_file = test_dir / f"{test_name}.rs"
    body = (
        "#[test]\n"
        "fn negtest_injected_failing_property() {\n"
        "    // Deliberately failing property assertion (Issue #45 negative test).\n"
        "    let left: u64 = 2;\n"
        "    let right: u64 = 3;\n"
        '    assert_eq!(left, right, "negtest: injected property failure");\n'
        "}\n"
    )
    test_dir.mkdir(parents=True, exist_ok=True)
    test_file.write_text(body, encoding="utf-8")
    try:
        rc, output = _run(
            ["cargo", "test", "-p", package, "--test", test_name],
            timeout,
        )
    finally:
        test_file.unlink(missing_ok=True)
    print(f"injected: cargo test -p {package} --test {test_name} (asserting 2 == 3)")
    print(f"observed exit: {rc}")
    if rc == 0:
        print(
            "FAIL: the injected failing property assertion exited 0 — the deep "
            "quality gate would stay green on a failing test",
            file=sys.stderr,
        )
        return 1
    if "negtest_injected_failing_property" not in output:
        print("FAIL: the failure output does not name the injected test", file=sys.stderr)
        return 1
    print(f"PASS: the injected failing property assertion failed with exit {rc}")
    return 0


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        print(
            "usage: deep_gate_injection.py <tool-install-failure|nonexistent-fuzz-target|failing-property-test> [arg]",
            file=sys.stderr,
        )
        return 2
    case = argv[1]
    if case == "tool-install-failure":
        tool = argv[2] if len(argv) > 2 else "cargo-fuzz"
        return assert_tool_installation_failure_fails(tool)
    if case == "nonexistent-fuzz-target":
        return assert_nonexistent_fuzz_target_fails()
    if case == "failing-property-test":
        return assert_failing_property_test_fails()
    print(f"unknown case {case!r}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))

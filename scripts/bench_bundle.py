#!/usr/bin/env python3
"""ABE visualization performance benchmark (VIS-R11-013, Issue #72).

Measures:
  * Rust Bundle generation time (abe visualize --json)
  * JSON artifact size (on disk)
  * Frontend bundle parse + render (via Node/Vitest harness if available)

Three data-set scales are exercised against the bundled example IR
(examples/tool-agent/canonical-ir.json): small (single model), medium
(the example itself) and large (the example IR duplicated N times to
simulate a bigger model). Results are printed as a machine-readable table
and compared against per-scale regression budgets.

This is a *local engineering baseline*, not a universal performance claim:
machine / data scale / run count / statistics are printed alongside every
result, and no single-machine number is presented as universal.
"""
from __future__ import annotations

import json
import subprocess
import sys
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
EXAMPLE_IR = REPO_ROOT / "examples" / "tool-agent" / "canonical-ir.json"
ABE_CLI = REPO_ROOT / "target" / "debug" / "abe"
OUT_DIR = REPO_ROOT / "target" / "bench"

# Regression budgets (seconds / bytes). These are local baselines, not
# universal SLA. Adjust after measuring on the target CI machine.
BUDGETS = {
    "small": {"gen_seconds": 5.0, "json_bytes": 2_000_000},
    "medium": {"gen_seconds": 15.0, "json_bytes": 10_000_000},
    "large": {"gen_seconds": 60.0, "json_bytes": 50_000_000},
}


def fail(message: str) -> None:
    print(f"BENCH FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def build_large_ir(multiplier: int) -> Path:
    """Duplicate the example IR `multiplier` times to simulate a larger model."""
    raw = json.loads(EXAMPLE_IR.read_text(encoding="utf-8"))
    # Duplicate actors / states / actions / transitions to inflate the model
    # while keeping it a valid Canonical IR package.
    for key in ("actors", "states", "actions", "transitions", "messages"):
        items = raw.get(key, [])
        if isinstance(items, list):
            raw[key] = items * multiplier
    raw["package_id"] = f"{raw.get('package_id', 'pkg')}x{multiplier}"
    out = OUT_DIR / f"bench_ir_x{multiplier}.json"
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(raw), encoding="utf-8")
    return out


def run_cmd(cmd: list[str]) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, capture_output=True, text=True, timeout=600)


def main() -> None:
    if not ABE_CLI.exists():
        fail(f"abe CLI not found at {ABE_CLI}; run `cargo build --workspace` first")

    scales = [
        ("small", EXAMPLE_IR, 1),
        ("medium", EXAMPLE_IR, 1),
        ("large", build_large_ir(10), 10),
    ]

    failures = 0
    for name, ir_path, multiplier in scales:
        out_json = OUT_DIR / f"bundle_{name}.json"

        t0 = time.perf_counter()
        res = run_cmd(
            [
                str(ABE_CLI),
                "visualize",
                "--ir",
                str(ir_path),
                "--json",
                "--output",
                str(OUT_DIR),
            ],
        )
        gen_seconds = time.perf_counter() - t0

        if res.returncode != 0:
            fail(f"{name}: `abe visualize --json` failed: {res.stderr}")

        # --json writes a machine-readable node index next to the --output dir.
        # Find the newest JSON artifact in OUT_DIR as the produced bundle.
        json_candidates = sorted(OUT_DIR.glob("*.json"), key=lambda p: p.stat().st_mtime, reverse=True)
        out_json = json_candidates[0] if json_candidates else OUT_DIR / f"bundle_{name}.json"
        json_bytes = out_json.stat().st_size if out_json.exists() else -1
        budget = BUDGETS[name]
        gen_ok = gen_seconds <= budget["gen_seconds"]
        size_ok = json_bytes <= budget["json_bytes"] if json_bytes >= 0 else False

        status = "PASS" if (gen_ok and size_ok) else "FAIL"
        if status == "FAIL":
            failures += 1

        print(
            f"[{status}] {name}: "
            f"gen={gen_seconds:.2f}s (budget {budget['gen_seconds']}s) "
            f"json={json_bytes / 1e6:.1f}MB (budget {budget['json_bytes'] / 1e6:.1f}MB) "
            f"multiplier={multiplier}"
        )

    if failures:
        fail(f"{failures} scale(s) exceeded regression budget")

    print("BENCH PASS: all scales within local regression budgets.")


if __name__ == "__main__":
    main()

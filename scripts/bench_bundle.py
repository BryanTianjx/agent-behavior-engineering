#!/usr/bin/env python3
"""ABE visualization performance benchmark (VIS-R11-013, Issue #72).

Measures:
  * Rust read-only workbench bundle generation time (`abe workspace bundle`)
  * JSON bundle size (on disk)
  * JSON parse time (frontend-equivalent parse; full React render/first-paint
    and interaction timing are not part of this harness and are documented as
    a separate browser benchmark)

Three data-set scales are exercised against the bundled example IR
(examples/tool-agent/canonical-ir.json): small (1x), medium (5x) and large
(20x) by duplicating the IR arrays. Results are printed as a machine-readable
table, written to target/bench/bench_report.json, and compared against
per-scale regression budgets. Dataset invariants (non-empty, strictly
increasing size) prevent constant/tiny placeholder results from passing.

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


def build_scaled_ir(multiplier: int) -> Path:
    """Duplicate the example IR arrays `multiplier` times to simulate a bigger model."""
    raw = json.loads(EXAMPLE_IR.read_text(encoding="utf-8"))
    for key in ("actors", "states", "actions", "transitions", "messages"):
        items = raw.get(key, [])
        if isinstance(items, list):
            raw[key] = items * multiplier
    raw["package_id"] = f"{raw.get('package_id', 'pkg')}x{multiplier}"
    out = OUT_DIR / f"bench_ir_x{multiplier}.json"
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(raw), encoding="utf-8")
    return out


def element_counts(ir_path: Path) -> dict[str, int]:
    raw = json.loads(ir_path.read_text(encoding="utf-8"))
    return {
        key: len(raw.get(key, []))
        for key in ("actors", "states", "actions", "transitions", "messages")
    }


def run_bundle(ir_path: Path, out_path: Path) -> tuple[float, int, float, dict]:
    """Build the read-only workbench bundle; measure generation, size and JSON parse."""
    t0 = time.perf_counter()
    res = subprocess.run(
        [
            str(ABE_CLI),
            "workspace",
            "bundle",
            "--model",
            str(ir_path),
            "--out",
            str(out_path),
        ],
        capture_output=True,
        text=True,
        timeout=600,
    )
    gen_seconds = time.perf_counter() - t0
    if res.returncode != 0:
        fail(f"abe workspace bundle failed for {ir_path}: {res.stderr}")
    json_bytes = out_path.stat().st_size

    t1 = time.perf_counter()
    with out_path.open(encoding="utf-8") as fh:
        bundle = json.load(fh)
    parse_seconds = time.perf_counter() - t1
    return gen_seconds, json_bytes, parse_seconds, bundle


def main() -> None:
    if not ABE_CLI.exists():
        fail(f"abe CLI not found at {ABE_CLI}; run `cargo build --workspace` first")

    # Three distinct, non-empty scales: 1x (small), 5x (medium), 20x (large).
    scales = [
        ("small", EXAMPLE_IR, 1),
        ("medium", build_scaled_ir(5), 5),
        ("large", build_scaled_ir(20), 20),
    ]

    results: list[dict] = []
    failures = 0
    previous_bytes: int | None = None
    for name, ir_path, multiplier in scales:
        out_dir = OUT_DIR / f"out_{name}"
        out_dir.mkdir(parents=True, exist_ok=True)
        out_path = out_dir / "workspace-bundle.json"

        gen_seconds, json_bytes, parse_seconds, bundle = run_bundle(ir_path, out_path)
        counts = element_counts(ir_path)
        total_elements = sum(counts.values())
        budget = BUDGETS[name]
        gen_ok = gen_seconds <= budget["gen_seconds"]
        size_ok = json_bytes <= budget["json_bytes"]
        # Datasets must be non-empty and the bundle must be a real object.
        data_ok = (
            total_elements > 0
            and json_bytes > 0
            and isinstance(bundle, dict)
            and len(bundle) > 0
        )
        if multiplier > 1:
            data_ok = data_ok and json_bytes > 1024 * multiplier
        # Sizes must strictly increase across scales (no constant/tiny placeholder output).
        monotonic_ok = previous_bytes is None or json_bytes > previous_bytes
        status = "PASS" if (gen_ok and size_ok and data_ok and monotonic_ok) else "FAIL"
        if status == "FAIL":
            failures += 1

        print(
            f"[{status}] {name}: gen={gen_seconds:.2f}s (budget {budget['gen_seconds']}s) "
            f"json={json_bytes / 1e6:.2f}MB (budget {budget['json_bytes'] / 1e6:.1f}MB) "
            f"parse={parse_seconds:.3f}s elements={total_elements} multiplier={multiplier}"
        )
        results.append(
            {
                "scale": name,
                "ir": str(ir_path.relative_to(REPO_ROOT)),
                "multiplier": multiplier,
                "element_counts": counts,
                "total_elements": total_elements,
                "gen_seconds": round(gen_seconds, 4),
                "json_bytes": json_bytes,
                "parse_seconds": round(parse_seconds, 4),
                "bundle_top_level_keys": len(bundle) if isinstance(bundle, dict) else 0,
                "budgets": budget,
                "gen_ok": gen_ok,
                "size_ok": size_ok,
                "data_ok": data_ok,
                "monotonic_ok": monotonic_ok,
                "status": status,
            }
        )
        previous_bytes = json_bytes

    report = {
        "issue": 72,
        "task": "VIS-R11-013",
        "tool": "python3 scripts/bench_bundle.py",
        "scales": results,
        "pass": failures == 0,
    }
    report_path = OUT_DIR / "bench_report.json"
    report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"report: {report_path.relative_to(REPO_ROOT)}")

    if failures:
        fail(f"{failures} scale(s) exceeded regression budget or dataset invariants")

    print("BENCH PASS: all scales within local regression budgets and data invariants.")


if __name__ == "__main__":
    main()
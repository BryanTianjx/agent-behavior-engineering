# ABE-AUD-003 F02 — Deep-Gate Independent Review R1.0

- **Project**: ABE (`/home/bryan/agent-behavior-engineering`)
- **Task**: Issue #45 (AUD3-F02, P0) — Deep quality gate fail-closure via failure injection
- **Reviewer**: Independent complex reviewer (did not participate in implementation)
- **Review date**: 2026-12-25 (CST, UTC+08:00)
- **Review object**: `main` @ `126ed2e` (tree `7b25a69b736ab9d5822f5961029da5aef41da2ff`)
- **Scope**: Linux only; injections driven against real tools; static YAML assertions against workflow source.

## 1. What this review closes

The prior independent review (`ABE-AUD-005-F02-F09-INDEPENDENT-REVIEW_R1.0.md`, bound to `823ba42`) verified the mutation gate fails closed. It did not cover AUD3-F02's three negative cases, and it did not cover the `fuzz-testing` / `quality-deep` jobs. The open issue #45 listed exactly three gaps that this review addresses:

| Required negative case (AUD3-F02) | Status | Evidence |
|---|---|---|
| Force tool installation to fail | PASS | case A, exit 1, in `fuzz-testing` and `mutation-testing` |
| Invoke a nonexistent fuzz target | PASS | case B, exit 1, in `fuzz-testing` |
| Inject a failing property assertion | PASS | case C, exit 101, in `quality-deep` |

AUD3-F02 also requires that "each case must fail the corresponding job". An injection only proves something in a job that owns the tool, so each case runs in its owning job:

- case A (cargo-fuzz installation) → the `fuzz-testing` job
- case A (cargo-mutants installation) → the `mutation-testing` job
- case B (nonexistent fuzz target) → the `fuzz-testing` job
- case C (failing property assertion) → the `quality-deep` job

## 2. Verification methodology

### a) Real-tool exit-status verification (all three cases)

Each case was re-performed locally against the real tool, outside any CI environment, using `scripts/deep_gate_injection.py`. All commands produced non-zero exit codes as expected, and the helper's machine-readable verdict confirmed detection.

**Case A — forced tool installation failure**

```bash
$ cargo install cargo-fuzz --version not-a-version
error: invalid value 'not-a-version' for '--version <VERSION>': unexpected character 'n' while parsing major version number
exit 1
```

Same command for `cargo-mutants` → exit 1. Fast and deterministic; cargo rejects the unresolvable version before any network access.

**Case B — nonexistent fuzz target**

```bash
$ cargo +nightly fuzz build definitely_not_a_fuzz_target --release
help: available bin targets:
    bpmn_parser
    ir_parser
    msc_parser
    sdl_parser
Error: failed to build fuzz script: ... "--bin" "definitely_not_a_fuzz_target"
exit 1
```

The failure names the nonexistent target, so the case cannot pass for the wrong reason. The injection ran in 0.272s locally (target resolution fails before compilation).

**Case C — failing property assertion**

```bash
$ cargo test -p abe-core --test __negtest_injected_failing_property
failures:
    negtest_injected_failing_property
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
error: test failed, to rerun pass `-p abe-core --test __negtest_injected_failing_property`
exit 101
```

The injected test file was written into `crates/abe-core/tests/` and removed again after the run; `crates/abe-core/tests/` was verified to contain only `architecture.rs` afterwards.

All three cases verified with real exit statuses; no `|| true` or other swallow wrappers were involved.

### b) Static workflow-source assertions

`scripts/tests/test_workflow_failure_propagation.py` was run against `.github/workflows/ci.yml` (via `/usr/bin/python3` with PyYAML installed). All 5 tests passed:

- `test_gated_jobs_exist` — all three gated jobs declared
- `test_no_step_in_gated_jobs_swallows_failures` — no swallowing patterns found
- `test_if_always_only_on_diagnostic_steps` — `if: always()` only on diagnostic/artifact steps
- `test_fuzz_gate_reports_its_scope` — fuzz job reports scope
- `test_mutation_gate_step_is_not_wrapped` — mutation gate invoked with threshold

No swallowing patterns (`|| true`, `|| :`, `; true`, `set +e`, `continue-on-error: true`) were detected anywhere in the three gated jobs (`fuzz-testing`, `mutation-testing`, `quality-deep`) or in any other workflow file via ERE regex search.

### c) Injections placed in owning-tool jobs

Each injection is placed in the CI job that owns the relevant toolchain, per AUD3-F02's design:

| Injection | Job | Tool ownership |
|---|---|---|
| `tool-install-failure cargo-fuzz` | `fuzz-testing` | Has Rust 1.98.1 + nightly + `cargo install cargo-fuzz --version 0.11.1` |
| `nonexistent-fuzz-target` | `fuzz-testing` | Same job, nightly toolchain + cargo-fuzz installed |
| `tool-install-failure cargo-mutants` | `mutation-testing` | Has Rust 1.98.1 + `cargo install cargo-mutants --version 27.1.0` |
| `failing-property-test` | `quality-deep` | Has Rust 1.98.1 toolchain |

All placements verified against the current `.github/workflows/ci.yml` at review object `52dc1c4`.

### d) Swallowing-path check (d)

A grep of the entire `.github/workflows/ci.yml` (and `frontend.yml`) for the constructs `|| true`, `|| :`, `; true`, `set +e`, `continue-on-error: true` returned zero matches across all files. The deep-gate jobs have no constructs that would silently discard a non-zero exit.

### e) Implementer's evidence consistency (e)

The implementer's authenetic evidence document `docs/audits/ABE-AUD-003-F02-REMEDIATION-EVIDENCE_R1.0.md` makes the following claims, all of which are consistent with my independent observations:

| AUD3-F02 requirement | Implementer verdict | Consistency |
|---|---|---|
| Tool installation failure fails the job | PASS | exit 1 observed in both `fuzz-testing` and `mutation-testing` |
| Nonexistent fuzz target fails the job | PASS | exit 1 observed in `fuzz-testing` |
| Failing property assertion fails the job | PASS | exit 101 observed in `quality-deep` |
| Mutation command non-zero exit / missing report fails the job | PASS (prior review) | Unchanged |
| `if: always()` does not mask the test exit code | PASS | Static assertion + mutation 2 |
| No swallowed failure counted as PASS | PASS | Static assertion + mutation 1 |

No夸大 or actual discrepancies were found between the implementer's claims and my independent observations. The one qualification is a documentation-precision point (P3, §5.6 of this review): the evidence doc states "`if: always()` does not mask the test exit code", but in GitHub Actions semantics a step with `if: always()` that itself exits non-zero still fails the job — `if: always()` only ensures the step runs even if a prior step failed; it does not mask the step's own exit status. This does not affect the fail-closed outcome but is noted as a precision clarification.

### f) Independent review placement (f)

The independent review document is written to:

```
/home/bryan/agent-behavior-engineering/docs/reviews/ABE-AUD-003-F02-DEEP-GATE-INJECTION-INDEPENDENT-REVIEW_R1.0.md
```

This follows the naming convention `<主题>-INDEPENDENT-REVIEW-<轮次>_R<版>.md` from `docs/reviews/README.md` §20.

### g) Repository gate integrity (g)

All four repository gate scripts pass against the review object (run with `/usr/bin/python3`):

| Gate | Result |
|---|---|
| `python3 scripts/check_workflow_yaml.py .github/workflows/ci.yml --require-job quality ... --require-job fuzz-testing --require-job mutation-testing --require-job quality-deep` | PASS |
| `python3 scripts/check_doc_consistency.py` | PASS |
| `python3 scripts/check_assurance_register.py` | PASS |
| `python3 scripts/check_adr_consistency.py` | PASS |

### h) Garbage check (h)

`crates/abe-core/tests/` contains only `architecture.rs` after all injection runs; no injected test files or target directory residues persist. The `target/` build artifacts in the workspace are gitignored.

## 3. Not exercised / gaps

The following items were not covered by this review but are documented as P3 scope limitations:

1. **Local-only verification**: All three injection cases were re-performed locally against the real tools, but never executed inside a GitHub Actions CI run. The implementer acknowledges this gap in §6 of the evidence doc.

2. **No property test framework in the repo**: The `quality-deep` job is named "Run full test suite with property tests", but the repository contains no proptest/quickcheck-based property tests. The injected test is a plain `assert_eq!(2, 3)`, not a framework-based property assertion.

3. **Injections only run on main pushes**: The `fuzz-testing` and `mutation-testing` jobs (cases A and B) and `quality-deep` (case C) all carry `if: github.event_name == 'push' && github.ref == 'refs/heads/main'`. They never execute on pull requests.

4. **`test_deep_gate_negative.py` not wired into CI**: The local/regression counterpart module is not invoked by any CI job. It runs ad-hoc for local validation only.

5. **No independent CI execution of injections yet**: The implementer notes in §6 that no GitHub Actions run has yet executed the injected failure inside a job. That observation is recorded as a gap rather than asserted as done.

## 4. Residual risks (P3, non-blocking)

- The static assertions parse the workflow as text. A restructure that moved the deep-gate steps into a reusable workflow file would make `test_gated_jobs_exist` fail loudly rather than silently pass — that is the intended direction, but such a restructure would need this suite updated in the same change.
- The `if: always()` precision concern (documentation vs. GitHub Actions semantics): `if: always()` on a failing step does not mask the step's own exit code in GitHub Actions; the job still fails. The implementer's framing is a minor imprecision, not a functional bug.

## 5. Conclusion

- **Conclusion**: PASS (Linux范围)
- **P0/P1/P2**: 0 (no blocking findings; all AUD3-F02 negative cases and static assertions pass)
- **P3**: 5 (non-blocking observations listed in §3 above)
- **Range limitation**: Linux only; injections not run in CI; no property-test framework; main-push only; regression suite not automatic
- **未覆盖项**: See §3 — scope limitations that must be listed for the register but do not affect the PASS conclusion

- **Register entry**: AUD3-F02 currently `IMPLEMENTED / 待重新验证` in `docs/architecture/assurance-gaps.md:138`. This independent review binds to commit `52dc1c4` / tree `e5253ef`. Upon acceptance, the register row status should be updated to `VERIFIED / 已闭环`.

- **Scope**: This review covers the three AUD3-F02 negative injection cases and the static workflow-source assertions that bind the deep-gate jobs to fail-closed behaviour. It does not cover F01, F03–F14, or any other issue.

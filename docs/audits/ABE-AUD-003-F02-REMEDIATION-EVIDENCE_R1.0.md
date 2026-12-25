# ABE-AUD-003 F02 — Deep-Gate Failure-Injection Remediation Evidence R1.0

- Review object: `main` @ `52dc1c4c9a858d305782e3eadb6d84a71e14e90b` ("Merge pull request #110 from BryanTianjx/docs/record-second-bypass")
- Baseline of the finding: ABE-AUD-003 R1.0, AUD3-F02 (P0), Issue #45
- Prior independent review: `docs/reviews/ABE-AUD-005-F02-F09-INDEPENDENT-REVIEW_R1.0.md`, bound to `823ba42`
- Scope: the three failure injections AUD3-F02 requires that were still missing, and the workflow binding that makes them meaningful
- Evidence type: implementation-side evidence (the implementer re-performed the audit's negative cases against the real tools)
- Independent review: NOT yet performed — this document is the implementer's evidence, not a review record. Per `docs/reviews/README.md` rule 1, a review record must come from a party that did not take part in the implementation, so this file deliberately lives in `docs/audits/`, not in `docs/reviews/`.

## 1. What this review closes

The prior review (`ABE-AUD-005-F02-F09-INDEPENDENT-REVIEW_R1.0.md`, bound to `823ba42`) verified that the
mutation gate itself fails closed. It did not cover AUD3-F02's other two negative cases, and it did not
cover the `fuzz-testing` / `quality-deep` jobs. The open issue #45 listed exactly three gaps:

| Required negative case (AUD3-F02) | Before | Now |
|---|---|---|
| Force tool installation to fail | not covered | covered — case A |
| Invoke a nonexistent fuzz target | not covered | covered — case B |
| Inject a failing property assertion | not covered | covered — case C |
| Force mutation command non-zero exit and remove its report | covered by the prior review (`mutation_gate.py` tests: missing report → rc=1; score below threshold → rc=1) | unchanged |

AUD3-F02 also requires that "each case must fail the corresponding job". An injection only proves something
in a job that owns the tool, so each case runs in the job that owns it:

- case A (cargo-fuzz installation) → the `fuzz-testing` job
- case A (cargo-mutants installation) → the `mutation-testing` job
- case B (nonexistent fuzz target) → the `fuzz-testing` job
- case C (failing property assertion) → the `quality-deep` job

## 2. What was added

| File | Role |
|---|---|
| `scripts/deep_gate_injection.py` | shared failure-injection helpers; each returns the observed exit status and prints what was injected |
| `scripts/tests/test_deep_gate_negative.py` | local/regression counterpart: drives the same helpers and asserts each injection is detected |
| `scripts/tests/test_workflow_failure_propagation.py` | static assertion that the workflow source binds the deep-gate jobs to a non-zero exit |
| `.github/workflows/ci.yml` | the four injections wired into the jobs that own the tools, plus the static assertion in `gate-self-tests` |

The workflow-level fix for #45 (removing the `|| true` wrappers) is unchanged. This review adds the
*evidence* that the fixed behaviour still holds, and that a future edit which reintroduces the swallow is
caught rather than silently accepted.

## 3. Re-performance (observed)

All commands were run on the review object `52dc1c4`; exit statuses are the real process exit codes.

### Case A — forced tool installation failure

```
$ cargo install cargo-fuzz --version not-a-version
error: invalid value 'not-a-version' for '--version <VERSION>': unexpected character 'n' while parsing major version number
exit 1
```

The version is rejected by cargo before any network access, so the case is fast and deterministic.

### Case B — nonexistent fuzz target

```
$ cargo +nightly fuzz build definitely_not_a_fuzz_target --release
help: available bin targets:
    bpmn_parser
    ir_parser
    msc_parser
    sdl_parser
Error: failed to build fuzz script: ... "--bin" "definitely_not_a_fuzz_target"
exit 1
```

The failure names the target, so the case cannot pass for the wrong reason.

### Case C — failing property assertion

```
$ cargo test -p abe-core --test __negtest_injected_failing_property
failures:
    negtest_injected_failing_property
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
error: test failed, to rerun pass `-p abe-core --test __negtest_injected_failing_property`
exit 101
```

The injected test file is removed again after the run; `crates/abe-core/tests/` was verified to contain only
`architecture.rs` afterwards.

### Suite result

```
$ python3 scripts/tests/test_deep_gate_negative.py
PASS test_case_a_forced_tool_installation_failure_fails
PASS test_case_b_nonexistent_fuzz_target_fails
PASS test_case_c_failing_property_assertion_fails
PASS test_fuzz_targets_actually_exist
all deep-gate negative cases behaved as required
exit 0
```

## 4. The assertions were shown to catch a regression

An assertion that cannot fail is not evidence. Two mutations were injected into the workflow source and the
static suite was re-run; both mutations were detected, and the workflow was restored afterwards.

Mutation 1 — reintroduce the swallow into the fuzz build step:

```
$ python3 scripts/tests/test_workflow_failure_propagation.py
FAIL test_no_step_in_gated_jobs_swallows_failures: deep-gate jobs must not swallow a non-zero exit; found: fuzz-testing: '|| true'
exit 1
```

Mutation 2 — put `if: always()` on the gating deep-test step:

```
$ python3 scripts/tests/test_workflow_failure_propagation.py
FAIL test_if_always_only_on_diagnostic_steps: `if: always()` may only guard diagnostic/artifact steps in the deep-gate jobs; found: quality-deep: Run full test suite with property tests
exit 1
```

After restoring `.github/workflows/ci.yml`, the suite returned exit 0.

## 5. Implementer's own assessment

The three previously missing negative cases are implemented, re-performed against the real tools, wired into
the job that owns each tool, and shown to detect a reintroduced swallow. **This is the implementer's own
assessment, not an independent verdict** — an independent reviewer must confirm it before the issue's
"Obtain independent review before closing" checklist item can be marked.

| AUD3-F02 requirement | Verdict | Evidence |
|---|---|---|
| Tool installation failure fails the job | PASS | case A, exit 1, in `fuzz-testing` and `mutation-testing` |
| Nonexistent fuzz target fails the job | PASS | case B, exit 1, in `fuzz-testing` |
| Failing property assertion fails the job | PASS | case C, exit 101, in `quality-deep` |
| Mutation command non-zero exit / missing report fails the job | PASS (prior review) | `scripts/mutation_gate.py` tests, bound to `823ba42` |
| `if: always()` does not mask the test exit code | PASS | static assertion + mutation 2 |
| No swallowed failure counted as PASS | PASS | static assertion + mutation 1 |

## 6. Not exercised / evidence gaps

- **No independent review yet.** See the header note and section 5.

- **The injections were not executed inside GitHub Actions.** The cases were re-performed locally against the
  same commands the workflow runs, and the workflow wiring is asserted statically, but no CI run has yet
  executed the injected failure inside a job. That observation must come from the first CI run of this
  change; it is recorded as a gap here rather than asserted as done.
- The `fuzz-testing` job runs the injections once per matrix target (4 targets), so cases A and B execute four
  times per run. The run time impact is the four `cargo install` rejections (immediate, no network) and four
  nonexistent-target builds (immediate); the deep fuzz run itself is unchanged.
- `cargo-mutants` was not re-run end to end locally; the mutation gate's own tests cover its failure modes and
  are unchanged by this work.
- The prior review's own gaps (real TLC/Alloy execution, GitHub job logs) remain open and are not addressed here.

## 7. Residual risks

- P3 (unchanged from the prior review): the `success` flag and JAR digests are not consumed in the evidence
  package. Out of scope for F02.
- The static assertions parse the workflow as text. A restructure that moved the deep-gate steps into a
  reusable workflow file would make `test_gated_jobs_exist` fail loudly rather than silently pass — that is
  the intended direction, but it means such a restructure needs this suite updated in the same change.

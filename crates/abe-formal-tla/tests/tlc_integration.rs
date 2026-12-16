//! TLC integration tests (Issue #6 / AUD-002-F03).
//!
//! These tests exercise the **real TLC binary** when it is available
//! (pinned version from `tools/tla/tool.lock.json`). When the binary
//! is not available, they are skipped — the unit tests in `src/` cover
//! the fail-closed behaviour (`Unknown` is never a pass).

use abe_formal_tla::counterexample::parse_output;
use abe_formal_tla::runner::{TlcOutcome, TlcRunner};

fn tla_jar() -> Option<String> {
    std::env::var("ABE_TLA_JAR")
        .ok()
        .filter(|p| std::path::Path::new(p).exists())
}

#[test]
fn tlc_forward_model_verifies() {
    // F03: a conforming model must yield `Verified` (not `Unknown`) when the real tool runs.
    let jar = match tla_jar() {
        Some(j) => j,
        None => {
            eprintln!("skipping: ABE_TLA_JAR not set or file missing");
            return;
        }
    };

    let mut runner = TlcRunner::default()
        .with_jar(&jar)
        .with_workdir("/tmp/abe-tla-ci-forward");
    runner.timeout_seconds = 60;

    assert!(
        runner.is_available(),
        "TLC (java + tla2tools.jar) must be available for this test"
    );

    // A trivial conforming model: no invariant violations, no deadlocks.
    // `EXTENDS Naturals` is required for the `+` operator; the artifact id must
    // equal the top-level module name (TLC file stem requirement).
    let module = r"----
---- MODULE ForwardModel ----
EXTENDS Naturals
VARIABLE x
Init == x = 0
Next == x' = x + 1
Constraint == x < 5
Spec == Init /\ [][Next]_x /\ Constraint
====
";

    let materialized = runner
        .materialize("ForwardModel", module, &[])
        .expect("materialize must succeed");
    let (outcome, output) = runner
        .run(&materialized.module, &materialized.config, 30)
        .expect("TLC must run");

    assert_eq!(
        outcome,
        TlcOutcome::Verified,
        "forward model must verify, output:\n{output}"
    );
}

#[test]
fn tlc_negative_model_finds_counterexample() {
    // F03: a model violating an invariant must yield `CounterexampleFound`
    // with a parseable trace (not `ToolError`, not `Timeout`, not `Unknown`).
    let jar = match tla_jar() {
        Some(j) => j,
        None => {
            eprintln!("skipping: ABE_TLA_JAR not set or file missing");
            return;
        }
    };

    let mut runner = TlcRunner::default()
        .with_jar(&jar)
        .with_workdir("/tmp/abe-tla-ci-negative");
    runner.timeout_seconds = 60;

    assert!(runner.is_available());

    // Invariant `x = 0` is violated on the first step (x becomes 1).
    let module = r"----
---- MODULE NegativeModel ----
EXTENDS Naturals
VARIABLE x
Init == x = 0
Next == x' = x + 1
Constraint == x < 5
Invariant_X_Is_Zero == x = 0
Spec == Init /\ [][Next]_x /\ Constraint
====
";

    let materialized = runner.materialize("NegativeModel", module, &[]).unwrap();
    let (outcome, output) = runner
        .run(&materialized.module, &materialized.config, 30)
        .unwrap();
    assert_eq!(
        outcome,
        TlcOutcome::CounterexampleFound,
        "negative model must produce a counterexample, output:\n{output}"
    );

    // The counterexample must be parseable into a trace.
    let example = parse_output("Invariant_X_Is_Zero", "1.7.4", &output);
    assert!(
        !example.trace.is_empty(),
        "counterexample trace must not be empty, render:\n{}",
        example.render()
    );
    assert!(!example.render().is_empty());
}

#[test]
fn tlc_unavailable_is_not_a_pass() {
    // F03: when the tool is missing, `is_available()` must be false —
    // the caller must not treat this as a pass.
    let runner = TlcRunner::default()
        .with_jar("/nonexistent/tla2tools.jar")
        .with_workdir("/tmp/abe-tla-ci-unavailable");

    assert!(
        !runner.is_available(),
        "missing jar must not count as an available tool (fail-closed)"
    );
}

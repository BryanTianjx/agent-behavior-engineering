//! Alloy integration tests (Issue #7 / AUD-002-F03).
//!
//! These tests exercise the **real Alloy Analyzer binary** when it is available
//! (pinned version 6.2.0 from `tools/alloy/tool.lock.json`). When the binary
//! is not available, they are skipped — the unit tests in `src/` cover
//! the fail-closed behaviour (`Unknown` is never a pass).

use abe_formal_alloy::runner::{AlloyOutcome, AlloyRunner};

fn alloy_jar() -> Option<String> {
    std::env::var("ABE_ALLOY_JAR")
        .ok()
        .filter(|p| std::path::Path::new(p).exists())
}

#[test]
fn alloy_forward_model_verifies() {
    // F03: a model whose assertion holds must yield `Unsatisfiable`
    // (no counterexample found) — not `Unknown` — when the real tool runs.
    let jar = match alloy_jar() {
        Some(j) => j,
        None => {
            eprintln!("skipping: ABE_ALLOY_JAR not set or file missing");
            return;
        }
    };

    let mut runner = AlloyRunner::default()
        .with_jar(&jar)
        .with_workdir("/tmp/abe-alloy-ci-forward");
    runner.timeout_seconds = 60;

    assert!(
        runner.is_available(),
        "Alloy Analyzer (java + org.alloytools.alloy.dist.jar) must be available for this test"
    );

    // A has exactly one element; assertion `oneA` (#A = 1) is valid → no counterexample.
    let model = "\
sig A {}
fact { #A = 1 }
assert oneA { #A = 1 }
check oneA
";

    let model_path = runner
        .materialize("test:forward", model)
        .expect("materialize must succeed");
    let (outcome, output) = runner.run(&model_path, 30).expect("Alloy must run");

    assert_eq!(
        outcome,
        AlloyOutcome::Unsatisfiable,
        "forward model (valid assertion) must yield Unsatisfiable, output:\n{output}"
    );
}

#[test]
fn alloy_negative_model_finds_counterexample() {
    // F03: a model whose assertion is violated must yield `Satisfiable`
    // (counterexample found) — not `ToolError`, not `Timeout`, not `Unknown`.
    let jar = match alloy_jar() {
        Some(j) => j,
        None => {
            eprintln!("skipping: ABE_ALLOY_JAR not set or file missing");
            return;
        }
    };

    let mut runner = AlloyRunner::default()
        .with_jar(&jar)
        .with_workdir("/tmp/abe-alloy-ci-negative");
    runner.timeout_seconds = 60;

    assert!(runner.is_available());

    // A has at least one element; assertion `atMostOne` (#A <= 1) can be violated
    // (A with 2 elements) → counterexample found.
    let model = "\
sig A {}
fact { #A >= 1 }
assert atMostOne { #A <= 1 }
check atMostOne
";

    let model_path = runner.materialize("test:negative", model).unwrap();
    let (outcome, output) = runner.run(&model_path, 30).unwrap();
    assert_eq!(
        outcome,
        AlloyOutcome::Satisfiable,
        "negative model must produce a counterexample, output:\n{output}"
    );
}

#[test]
fn alloy_unavailable_is_not_a_pass() {
    // F03: when the tool is missing, `is_available()` must be false —
    // the caller must not treat this as a pass.
    let runner = AlloyRunner::default()
        .with_jar("/nonexistent/org.alloytools.alloy.dist.jar")
        .with_workdir("/tmp/abe-alloy-ci-unavailable");

    assert!(
        !runner.is_available(),
        "missing jar must not count as an available tool (fail-closed)"
    );
}

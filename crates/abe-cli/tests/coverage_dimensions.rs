use std::process::Command;

/// #69: the assurance CLI must expose the five coverage dimensions with data
/// sources, and must not fabricate data it was not given (projection/requirement
/// are explicitly not evaluated when no view/verification inputs are supplied).
#[test]
fn assurance_json_exposes_five_coverage_dimensions_with_data() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("abe-cli is under crates")
        .parent()
        .expect("crates is under the repo");
    let ir = repo.join("examples/tool-agent/canonical-ir.json");
    let contract = repo.join("examples/tool-agent/generated/tool-agent.contract.json");
    let events = repo.join("examples/tool-agent/generated/runtime/events.json");

    let output = Command::new(env!("CARGO_BIN_EXE_abe"))
        .arg("assurance")
        .arg("--ir")
        .arg(&ir)
        .arg("--contract")
        .arg(&contract)
        .arg("--events")
        .arg(&events)
        .arg("--json")
        .output()
        .expect("run `abe assurance`");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("assurance JSON is valid");
    let coverage = json["coverage"]
        .as_object()
        .expect("top-level coverage object");

    for dimension in ["projection", "model", "requirement", "runtime", "test"] {
        assert!(
            coverage.contains_key(dimension),
            "missing dimension `{dimension}`"
        );
    }

    // Data-backed dimensions must be evaluated with non-empty totals.
    assert_eq!(coverage["model"]["evaluated"].as_bool(), Some(true));
    assert!(coverage["model"]["total"].as_u64().unwrap_or(0) > 0);
    assert_eq!(coverage["runtime"]["evaluated"].as_bool(), Some(true));
    assert!(coverage["runtime"]["total"].as_u64().unwrap_or(0) > 0);
    assert_eq!(coverage["test"]["evaluated"].as_bool(), Some(true));
    assert!(coverage["test"]["total"].as_u64().unwrap_or(0) > 0);

    // Inputs not supplied must be explicit not-evaluated, never a pass/fabricated number.
    assert_eq!(coverage["projection"]["evaluated"].as_bool(), Some(false));
    assert_eq!(coverage["projection"]["covered"].as_u64(), None);
    assert_eq!(coverage["requirement"]["evaluated"].as_bool(), Some(false));
    assert_eq!(coverage["requirement"]["covered"].as_u64(), None);
}

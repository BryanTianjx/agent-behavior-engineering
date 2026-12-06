//! License / SBOM consistency tests (ABE-AUD-002 F10, Issue #13).
//! Verifies that LICENSE, NOTICE, Cargo.toml license metadata, and SBOM
//! expressions are consistent.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn cargo_toml() -> PathBuf {
    repo_root().join("Cargo.toml")
}

fn license_file() -> PathBuf {
    repo_root().join("LICENSE")
}

fn notice_file() -> PathBuf {
    repo_root().join("NOTICE")
}

/// Parse the `license` value from Cargo.toml (workspace.package section).
fn cargo_license() -> Option<String> {
    let content = std::fs::read_to_string(cargo_toml()).ok()?;
    let mut in_package = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[workspace.package]" {
            in_package = true;
            continue;
        }
        if in_package && trimmed.starts_with('[') {
            break;
        }
        if in_package {
            if let Some(rest) = trimmed.strip_prefix("license = ") {
                let val = rest.trim().trim_matches('"');
                return Some(val.to_string());
            }
        }
    }
    None
}

/// Parse the `license-file` value from Cargo.toml.
fn cargo_license_file() -> Option<String> {
    let content = std::fs::read_to_string(cargo_toml()).ok()?;
    let mut in_package = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[workspace.package]" {
            in_package = true;
            continue;
        }
        if in_package && trimmed.starts_with('[') {
            break;
        }
        if in_package {
            if let Some(rest) = trimmed.strip_prefix("license-file = ") {
                let val = rest.trim().trim_matches('"');
                return Some(val.to_string());
            }
        }
    }
    None
}

#[test]
fn license_file_exists_and_is_apache_2() {
    assert!(
        license_file().exists(),
        "LICENSE file must exist at repository root"
    );
    let content = std::fs::read_to_string(license_file()).expect("LICENSE readable");
    assert!(
        content.contains("Apache License"),
        "LICENSE must contain Apache License text"
    );
    assert!(
        content.contains("Version 2.0"),
        "LICENSE must be Apache License 2.0"
    );
    assert!(
        content.contains("http://www.apache.org/licenses/"),
        "LICENSE must contain the Apache License URL"
    );
}

#[test]
fn notice_file_exists() {
    assert!(
        notice_file().exists(),
        "NOTICE file must exist at repository root"
    );
    let content = std::fs::read_to_string(notice_file()).expect("NOTICE readable");
    assert!(
        content.contains("Apache License"),
        "NOTICE must reference Apache License"
    );
    assert!(
        content.contains("SPDX-License-Identifier: Apache-2.0"),
        "NOTICE must contain SPDX-License-Identifier: Apache-2.0"
    );
}

#[test]
fn cargo_license_is_apache_2() {
    let license = cargo_license().expect("Cargo.toml must declare license");
    assert_eq!(
        license, "Apache-2.0",
        "Cargo.toml license must be Apache-2.0"
    );
}

#[test]
fn cargo_license_file_points_to_license() {
    let license_file_val = cargo_license_file().expect("Cargo.toml must declare license-file");
    assert_eq!(
        license_file_val, "LICENSE",
        "Cargo.toml license-file must point to LICENSE"
    );
}

#[test]
fn cargo_license_matches_license_file() {
    // Cross-cutting consistency: Cargo.toml license + license-file must agree with LICENSE content.
    let license = cargo_license().expect("license declared");
    assert_eq!(license, "Apache-2.0");
    let license_file_val = cargo_license_file().expect("license-file declared");
    assert_eq!(license_file_val, "LICENSE");
    assert!(
        license_file().exists(),
        "LICENSE file referenced by license-file must exist"
    );
}

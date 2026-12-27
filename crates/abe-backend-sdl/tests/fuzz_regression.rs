//! Fuzz crash regression tests for the SDL parser (ABE-AUD-003 R1.0, AUD3-F08 / Issue #51).

use std::path::{Path, PathBuf};

use abe_backend_sdl::parse_sdl;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn crash_dir() -> PathBuf {
    repo_root().join("tests").join("fuzz").join("crashes")
}

#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn fixture_names() -> Vec<String> {
    let dir = crash_dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("crash dir readable")
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext == "sdl")
                .unwrap_or(false)
        })
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

#[test]
#[expect(clippy::unwrap_used, reason = "test: fixture values are always valid")]
fn sdl_crash_fixtures_do_not_panic() {
    let names = fixture_names();
    assert!(
        !names.is_empty(),
        "at least one SDL crash fixture must exist"
    );
    for name in &names {
        let path = crash_dir().join(name);
        let input = std::fs::read_to_string(&path)
            .unwrap_or_else(|_| panic!("fixture {name} must be readable"));
        let result = std::panic::catch_unwind(|| parse_sdl(&input));
        assert!(
            result.is_ok(),
            "SDL parser must not panic on crash fixture {name}"
        );
        let _ = result.unwrap();
    }
}

#[test]
#[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
fn sdl_crash_fixture_is_recorded_in_crashes_md() {
    let md = crash_dir().join("CRASHES.md");
    let content = std::fs::read_to_string(&md).expect("CRASHES.md readable");
    for name in &fixture_names() {
        assert!(
            content.contains(name),
            "crash fixture {name} must be listed in CRASHES.md"
        );
    }
}

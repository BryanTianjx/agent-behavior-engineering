//! Alloy Analyzer subprocess invocation.
//!
//! The invocation form is **not** invented in code: launcher, artifact name, and argument order all come from
//! `tools/alloy/tool.lock.json`, and `tests/argv_contract.rs` pins them token by token
//! (QA-002: earlier code put the model path directly after `-jar`, so java treated `.als` as a jar
//! and reported `Unable to access jarfile`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use abe_core::toolpin::ToolPin;
use abe_core::{Error, Result};

/// Fallback value when no artifact name is registered (**not** a version declaration, only used to locate the file).
const FALLBACK_ARTIFACT_NAME: &str = "org.alloytools.alloy.dist.jar";

/// Launch mode.
///
/// The production path is [`AlloyLaunch::Pinned`]: `<launcher> -jar <workdir>/<artifact> <model.als>`,
/// corresponding one-to-one with the `invocation` in `tools/alloy/tool.lock.json`.
/// [`AlloyLaunch::Direct`] is only for an explicitly given executable (a test double or a local wrapper script);
/// it has no `-jar` prefix, so it **cannot** count as an invocation "aligned with the manifest".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlloyLaunch {
    /// Launch via `<launcher> -jar <artifact>` according to the registered manifest.
    #[default]
    Pinned,
    /// Execute the given launcher directly (passing it only the model path).
    Direct,
}

/// Alloy execution outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AlloyOutcome {
    /// An instance was found.
    Satisfiable,
    /// No instance was found (counterexample).
    Unsatisfiable,
    /// Outcome unknown.
    Unknown,
    /// Timed out.
    Timeout,
    /// Tool error.
    ToolError,
    /// Tool unavailable.
    ToolUnavailable,
}

/// Alloy runner.
#[derive(Clone, Debug)]
pub struct AlloyRunner {
    /// Launcher executable (the manifest's `launcher` under `Pinned`, i.e. `java`).
    pub binary: String,
    /// Launch mode.
    pub launch: AlloyLaunch,
    /// Explicitly specified artifact jar; when `None`, located at `<workdir>/<artifact.name>`.
    pub jar: Option<PathBuf>,
    /// Pinned tool version.
    pub tool_version: String,
    /// Timeout in seconds.
    pub timeout_seconds: u64,
    /// JVM heap limit (MB), corresponding to the registered `-Xmx<heap>M` (audit ABE-010).
    pub memory_limit_mb: u64,
    /// Directory where the model is written (`None` uses `abe-formal-alloy/` under the system temp directory).
    pub workdir: Option<PathBuf>,
    /// Counterexample archive directory (`None` writes the counterexample only into the report, not to disk).
    pub archive_dir: Option<PathBuf>,
    /// Alternative tool registration manifest (raw JSON) that governs the artifact digest.
    ///
    /// The expected digest of the artifact about to be executed is **always** read from a
    /// registration manifest; the embedded `tools/alloy/tool.lock.json` is the default and
    /// the only registration production uses. This override exists so that a *test double*
    /// can register its own artifact — the digest still has to match, it is simply
    /// registered for that artifact.
    pub lock_manifest: Option<String>,
}

impl Default for AlloyRunner {
    fn default() -> Self {
        Self {
            // Launcher, artifact, and version all come from `tools/alloy/tool.lock.json` (ABE-ENG-001 §4, §11);
            // no version string is hard-coded in code.
            binary: crate::toolchain::pinned_launcher()
                .unwrap_or("java")
                .to_string(),
            launch: AlloyLaunch::Pinned,
            jar: None,
            tool_version: crate::toolchain::pinned_version()
                .unwrap_or(crate::toolchain::UNREGISTERED_VERSION)
                .to_string(),
            timeout_seconds: 60,
            memory_limit_mb: 2048,
            workdir: None,
            archive_dir: None,
            lock_manifest: None,
        }
    }
}

impl AlloyRunner {
    /// Construct a runner that uses the given launcher directly ([`AlloyLaunch::Direct`]).
    ///
    /// Supplying a launcher explicitly means the caller owns the launch prefix, so this path does not participate
    /// in the "argv aligned with the manifest" contract; use `AlloyRunner::default()` when the contract is required.
    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            launch: AlloyLaunch::Direct,
            ..Self::default()
        }
    }

    /// Set the launch mode.
    pub fn with_launch(mut self, launch: AlloyLaunch) -> Self {
        self.launch = launch;
        self
    }

    /// Explicitly specify the artifact jar (overriding `<workdir>/<artifact.name>`).
    pub fn with_jar(mut self, jar: impl Into<PathBuf>) -> Self {
        self.jar = Some(jar.into());
        self
    }

    /// Artifact jar path: `with_jar` takes precedence, otherwise the registered artifact name under this work directory.
    pub fn jar_path(&self) -> PathBuf {
        if let Some(jar) = &self.jar {
            return jar.clone();
        }
        let artifact = crate::toolchain::pinned_artifact_name().unwrap_or(FALLBACK_ARTIFACT_NAME);
        self.resolved_workdir().join(artifact)
    }

    /// The effective work directory for this run (a fixed subdirectory of the system temp directory when `workdir` is unset).
    fn resolved_workdir(&self) -> PathBuf {
        self.workdir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("abe-formal-alloy"))
    }

    /// Set the effective JVM heap limit (MB) for this run, corresponding to the registered `-Xmx<heap>M` (audit ABE-010).
    /// This means "heap limit enforced", not a hard process RSS cap.
    pub fn with_memory_limit_mb(mut self, mb: u64) -> Self {
        self.memory_limit_mb = mb;
        self
    }

    /// Set the counterexample archive directory.
    pub fn with_archive_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.archive_dir = Some(dir.into());
        self
    }

    /// Register an alternative tool registration manifest (raw JSON, `abe.toolpin/v1`).
    ///
    /// The manifest stays the single source of truth for the expected artifact digest:
    /// an alternative manifest must declare the schema, a pinned version and the artifact
    /// checksum. This is a **test double** hook — production uses the embedded
    /// `tools/alloy/tool.lock.json`.
    pub fn with_lock_manifest(mut self, manifest: impl Into<String>) -> Self {
        self.lock_manifest = Some(manifest.into());
        self
    }

    /// The registration that governs the artifact digest (alternative manifest, or the embedded one).
    fn registration(&self) -> Option<ToolPin> {
        match &self.lock_manifest {
            Some(raw) => crate::toolchain::tool_from_manifest(raw),
            None => crate::toolchain::pinned_tool().cloned(),
        }
    }

    /// The expected SHA-256 digest of the artifact, as registered.
    ///
    /// `None` means the registration pins no usable checksum — in that case the artifact
    /// cannot be verified and must not be executed.
    fn expected_artifact_digest(&self) -> Option<String> {
        let pin = self.registration()?;
        let checksum = pin.artifact.as_ref()?.checksum.as_ref()?;
        let value = checksum.value.as_deref()?.trim();
        if value.is_empty() {
            return None;
        }
        Some(value.to_ascii_lowercase())
    }

    /// Verify the artifact about to be executed against the registered digest (fail closed).
    ///
    /// A versioned download URL is not an integrity guarantee, and a jar handed to the
    /// runner from the environment (`ABE_ALLOY_JAR`) is exactly the artifact an attacker
    /// could replace. The digest therefore comes from the registration manifest
    /// (`tools/alloy/tool.lock.json`) and a mismatch refuses the run: an unverified
    /// artifact is never executed, and never reported as a pass.
    pub fn verify_artifact_digest(&self) -> Result<()> {
        let jar = self.jar_path();
        let Some(expected) = self.expected_artifact_digest() else {
            return Err(Error::Other(format!(
                "no sha256 checksum is registered for the Alloy artifact {} — the artifact \
                 cannot be verified and must not be executed (this is NOT a pass)",
                jar.display()
            )));
        };
        let algorithm = self
            .registration()
            .and_then(|pin| pin.artifact)
            .and_then(|artifact| artifact.checksum)
            .map(|checksum| checksum.algorithm)
            .unwrap_or_default();
        if !algorithm.eq_ignore_ascii_case("sha256") {
            return Err(Error::Other(format!(
                "the Alloy artifact {} is registered with the unsupported checksum algorithm \
                 '{algorithm}' — only sha256 can be verified here (this is NOT a pass)",
                jar.display()
            )));
        }
        let bytes = std::fs::read(&jar).map_err(|error| {
            Error::Other(format!(
                "the Alloy artifact {} cannot be read: {error} (tool unavailable; this is NOT a pass)",
                jar.display()
            ))
        })?;
        let actual = abe_core::Digest::of_bytes(&bytes).as_str().to_string();
        if actual != expected {
            return Err(Error::Other(format!(
                "the Alloy artifact {} does not match the registered digest: expected sha256 \
                 {expected}, got {actual} — refusing to execute an unverified artifact \
                 (this is NOT a pass)",
                jar.display()
            )));
        }
        Ok(())
    }

    /// Set the directory where the model is written.
    pub fn with_workdir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.workdir = Some(dir.into());
        self
    }

    /// The argument list actually handed to the launcher (including the program name, with no implicit arguments).
    ///
    /// This is the **only** construction point aligned with the `invocation` in `tools/alloy/tool.lock.json`:
    /// `run()` builds the `Command` directly from it, and the contract test asserts it as well.
    pub fn command_argv(&self, model: &Path) -> Vec<String> {
        // The registered invocation uses `/` as the path separator; Java accepts
        // `/` on Windows, so emit forward slashes to keep the argv token-stable
        // across platforms (otherwise Windows emits `\\` and the argv contract
        // test fails).
        let model = Self::normalize_sep(&model.to_string_lossy());
        let jar = Self::normalize_sep(&self.jar_path().to_string_lossy());
        match self.launch {
            AlloyLaunch::Pinned => vec![
                self.binary.clone(),
                // ABE-010: `java [options] -jar …`; the heap limit follows the launcher, before `-jar`.
                format!("-Xmx{}M", self.memory_limit_mb),
                "-jar".to_string(),
                jar,
                // Alloy 6.x CLI uses subcommands; `exec` runs the model and
                // writes solutions/receipt.json. A bare path is treated as a
                // command name and yields "no such command" (CI 49810957279).
                "exec".to_string(),
                model,
            ],
            AlloyLaunch::Direct => vec![self.binary.clone(), model],
        }
    }

    /// Normalize path separators to `/` so argv tokens match the registered
    /// invocation on every platform (Java accepts `/` on Windows).
    fn normalize_sep(path: &str) -> String {
        path.replace('\\', "/")
    }

    /// Write the projected model to disk and return an executable path.
    ///
    /// The Analyzer can only read files; the projection is in-memory text, so it must be written before verification.
    pub fn materialize(&self, artifact_id: &str, content: &str) -> std::io::Result<PathBuf> {
        let dir = self.resolved_workdir();
        std::fs::create_dir_all(&dir)?;
        let stem: String = artifact_id
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                    ch
                } else {
                    '_'
                }
            })
            .collect();
        let stem = if stem.is_empty() {
            "projection".to_string()
        } else {
            stem
        };
        let path = dir.join(format!("{stem}.als"));
        std::fs::write(&path, content)?;
        Ok(path)
    }

    /// Whether the tool is available.
    ///
    /// Under `Pinned`, "available" requires two things at once: the registered launcher runs, **and**
    /// the registered artifact jar is actually in the work directory. Probing only `java` would report "JVM present, no jar"
    /// as available, inevitably leading to a tool error — that would disguise unavailability as verifiability.
    pub fn is_available(&self) -> bool {
        let launcher_ok = launcher_answers(&self.binary, "-version");
        match self.launch {
            AlloyLaunch::Pinned => {
                let jar = self.jar_path();
                let jar_ok = jar
                    .metadata()
                    .map(|meta| meta.is_file() && meta.len() > 0)
                    .unwrap_or(false);
                jar_ok && launcher_ok
            }
            AlloyLaunch::Direct => launcher_ok,
        }
    }

    /// Run the Analyzer.
    ///
    /// `timeout_seconds` is supplied by the caller: the wall-clock timeout is enforced by ABE (ABE-ENG-001 §11);
    /// a timeout returns `Timeout`, which **must not** be treated as a pass.
    pub fn run(&self, model_path: &Path, timeout_seconds: u64) -> Result<(AlloyOutcome, String)> {
        if !model_path.exists() {
            return Err(Error::Other(format!(
                "alloy model {} does not exist",
                model_path.display()
            )));
        }
        // Fail closed **before** anything is executed: under the pinned launch the
        // artifact handed to the JVM must be the registered one. A jar supplied from
        // the environment (`ABE_ALLOY_JAR`) is exactly the artifact that could have been
        // replaced, so its digest is verified against the lock manifest first
        // (ABE-AUD-005 R1.0, Issue #78). The direct launch mode passes no jar to the
        // launcher, so there is no registered artifact to verify there.
        if self.launch == AlloyLaunch::Pinned {
            self.verify_artifact_digest()?;
        }
        let argv = self.command_argv(model_path);
        // Subprocess supervision (audit ABE-011): concurrently consume stdout/stderr + terminate the whole process group on timeout.
        // The old implementation only polled `try_wait()` without reading pipes; once tool output filled the 64 KiB buffer,
        // both sides blocked and were misread as TIMEOUT — turning "tool error" into "timeout".
        let supervised = abe_model::process::supervise(
            &argv,
            Duration::from_secs(timeout_seconds.max(1)),
            abe_model::process::DEFAULT_OUTPUT_LIMIT_BYTES,
        )
        .map_err(|error| Error::Other(format!("{error} (tool unavailable; this is NOT a pass)")))?;

        if supervised.timed_out {
            // A timeout is itself a conclusion: the tool may have spawned children still holding the pipes,
            // so we cannot turn "timeout" into an actual wait just to collect full output.
            let mut detail = format!("killed after the {timeout_seconds}s wall-clock limit");
            if supervised.killed_process_group {
                detail.push_str("; the whole process group was terminated");
            } else {
                detail.push_str("; only the direct child process was terminated");
            }
            if supervised.truncated {
                detail.push_str("; the captured output was truncated");
            }
            return Ok((AlloyOutcome::Timeout, detail));
        }

        let mut combined = supervised.combined();
        if supervised.truncated {
            combined.push_str("\n[abe: the captured output was truncated at the configured limit]");
        }

        let outcome = if combined.contains("No counterexample found")
            || combined.contains("UNSAT")
            || combined.contains(" unsatisfiable ")
            || combined.to_lowercase().contains("unsat")
        {
            AlloyOutcome::Unsatisfiable
        } else if combined.contains("Counterexample found")
            || combined.contains("Instance found")
            || combined.contains(" SAT")
            || combined.contains(" SAT\r")
        {
            AlloyOutcome::Satisfiable
        } else if combined.to_lowercase().contains("timeout") {
            AlloyOutcome::Timeout
        } else {
            AlloyOutcome::ToolError
        };
        Ok((outcome, combined))
    }
}

/// Whether the launcher returns a success exit code for the probe argument.
fn launcher_answers(binary: &str, probe: &str) -> bool {
    Command::new(binary)
        .arg(probe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Register the placeholder artifact as a test double.
    ///
    /// The runner verifies the artifact digest against the registration manifest
    /// (`tools/alloy/tool.lock.json` by default). A test double is not the pinned
    /// artifact, so it registers itself — the digest still has to match, it is simply
    /// registered for that artifact.
    fn register_test_double(runner: &mut AlloyRunner, bytes: &[u8]) {
        let digest = abe_core::Digest::of_bytes(bytes).as_str().to_string();
        runner.lock_manifest = Some(format!(
            r#"{{"schema":"abe.toolpin/v1","tool_id":"alloy-test-double","tool_name":"Alloy test double","launcher":"java","version":"6.2.0","artifact":{{"name":"org.alloytools.alloy.dist.jar","url":"file:///test-double/org.alloytools.alloy.dist.jar","checksum":{{"algorithm":"sha256","value":"{digest}"}}}}}}"#
        ));
    }

    #[test]
    fn pinned_argv_puts_the_jar_after_dash_jar_and_the_model_last() {
        let workdir = PathBuf::from("/tmp/abe-alloy-argv");
        let runner = AlloyRunner::default().with_workdir(&workdir);
        let model = workdir.join("alloy_pkg.als");
        let norm = |p: &Path| p.to_string_lossy().replace('\\', "/");
        assert_eq!(
            runner.command_argv(&model),
            vec![
                "java".to_string(),
                format!("-Xmx{}M", runner.memory_limit_mb),
                "-jar".to_string(),
                norm(&workdir.join("org.alloytools.alloy.dist.jar")),
                "exec".to_string(),
                norm(&model),
            ]
        );
    }

    #[test]
    fn explicit_jar_overrides_the_workdir_artifact() {
        let runner = AlloyRunner::default()
            .with_workdir("/tmp/abe-alloy-argv")
            .with_jar("/opt/alloy/alloy.jar");
        assert_eq!(runner.jar_path(), PathBuf::from("/opt/alloy/alloy.jar"));
        let argv = runner.command_argv(Path::new("/tmp/m.als"));
        assert_eq!(argv[3], "/opt/alloy/alloy.jar");
        assert_eq!(argv[4], "exec");
        assert_eq!(argv[5], "/tmp/m.als");
    }

    #[test]
    fn direct_launcher_receives_the_model_without_dash_jar() {
        let runner = AlloyRunner::new("/usr/local/bin/alloy");
        let argv = runner.command_argv(Path::new("/tmp/m.als"));
        assert_eq!(argv, vec!["/usr/local/bin/alloy", "/tmp/m.als"]);
        assert!(!argv.contains(&"-jar".to_string()));
    }

    #[test]
    fn pinned_availability_requires_both_launcher_and_jar() {
        let dir = std::env::temp_dir().join(format!("abe-alloy-avail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");

        let mut runner = AlloyRunner::default().with_workdir(&dir);
        // Portable no-op launcher that exits 0 on `-version`, used to verify the
        // "launcher available" and "artifact present" conditions separately.
        // `/bin/true` is Unix-only; on Windows a `.bat` is used instead because
        // `Command::new` cannot execute it directly otherwise.
        runner.binary = noop_launcher(&dir).to_string_lossy().into_owned();
        assert!(
            !runner.is_available(),
            "a missing jar must not count as an available tool"
        );

        std::fs::write(runner.jar_path(), b"jar placeholder").expect("write jar placeholder");
        assert!(
            runner.is_available(),
            "launcher + jar must both be required, not just the launcher"
        );

        runner.binary = "abe-nonexistent-java-for-tests".to_string();
        assert!(
            !runner.is_available(),
            "a missing launcher must not count as an available tool"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The artifact digest check must refuse an artifact that is not the registered one.
    ///
    /// Before the check was moved into the crate, a jar supplied from the environment
    /// (`ABE_ALLOY_JAR`) was executed without any verification: the digest was only
    /// verified by the CI workflow, so a locally supplied jar ran unverified.
    #[test]
    fn the_default_registration_refuses_an_unregistered_artifact() {
        let dir = std::env::temp_dir().join(format!("abe-alloy-digest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");

        let runner = AlloyRunner::default().with_workdir(&dir);
        std::fs::write(runner.jar_path(), b"not the pinned artifact").expect("write placeholder");
        let error = runner
            .verify_artifact_digest()
            .expect_err("an unregistered artifact must be refused");
        let message = error.to_string();
        assert!(
            message.contains("does not match the registered digest"),
            "got: {message}"
        );
        assert!(message.contains("NOT a pass"), "got: {message}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A missing artifact is not a pass either: the run must fail closed.
    #[test]
    fn a_missing_artifact_is_refused() {
        let dir = std::env::temp_dir().join(format!("abe-alloy-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");

        let runner = AlloyRunner::default().with_workdir(&dir);
        let error = runner
            .verify_artifact_digest()
            .expect_err("a missing artifact must be refused");
        let message = error.to_string();
        assert!(message.contains("cannot be read"), "got: {message}");
        assert!(message.contains("NOT a pass"), "got: {message}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A test double registers its own artifact; the digest still has to match.
    #[test]
    fn a_registered_test_double_artifact_is_accepted() {
        let dir = std::env::temp_dir().join(format!("abe-alloy-double-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");

        let bytes = b"test double artifact";
        let runner = AlloyRunner::default().with_workdir(&dir);
        std::fs::write(runner.jar_path(), bytes).expect("write test double");
        assert!(
            runner.verify_artifact_digest().is_err(),
            "the unregistered test double must be refused"
        );

        let mut runner = runner;
        register_test_double(&mut runner, bytes);
        runner
            .verify_artifact_digest()
            .expect("a registered test double artifact must be accepted");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Write a launcher that exits 0 for any argument, returning its path.
    fn noop_launcher(dir: &std::path::Path) -> std::path::PathBuf {
        let path = dir.join(if cfg!(windows) { "noop.bat" } else { "noop.sh" });
        #[cfg(windows)]
        std::fs::write(&path, "@exit /b 0\r\n").expect("write no-op launcher");
        #[cfg(unix)]
        {
            std::fs::write(&path, "#!/bin/sh\nexit 0\n").expect("write no-op launcher");
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("chmod no-op launcher");
        }
        path
    }

    #[cfg(unix)]
    #[test]
    fn exec_unsat_output_is_unsatisfiable() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().expect("temp dir");
        let workdir = dir.path();
        let model = workdir.join("m.als");
        std::fs::write(&model, "MODEL").expect("model");
        std::fs::write(workdir.join("org.alloytools.alloy.dist.jar"), b"jar").expect("jar");
        let script = workdir.join("fake-java.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '%s\\n' '00. check oneA 0 UNSAT'\n",
        )
        .expect("fake launcher");
        let mut perms = std::fs::metadata(&script).expect("metadata").permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).expect("chmod");

        let mut runner = AlloyRunner::default().with_workdir(workdir);
        runner.binary = script.to_string_lossy().to_string();
        register_test_double(&mut runner, b"jar");
        let (outcome, output) = runner.run(&model, 30).expect("run");
        assert_eq!(outcome, AlloyOutcome::Unsatisfiable, "output: {output}");
    }

    #[cfg(unix)]
    #[test]
    fn exec_sat_output_is_satisfiable() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().expect("temp dir");
        let workdir = dir.path();
        let model = workdir.join("m.als");
        std::fs::write(&model, "MODEL").expect("model");
        std::fs::write(workdir.join("org.alloytools.alloy.dist.jar"), b"jar").expect("jar");
        let script = workdir.join("fake-java.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '%s\\n' '00. check atMostOne 0/1     SAT'\n",
        )
        .expect("fake launcher");
        let mut perms = std::fs::metadata(&script).expect("metadata").permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).expect("chmod");

        let mut runner = AlloyRunner::default().with_workdir(workdir);
        runner.binary = script.to_string_lossy().to_string();
        register_test_double(&mut runner, b"jar");
        let (outcome, output) = runner.run(&model, 30).expect("run");
        assert_eq!(outcome, AlloyOutcome::Satisfiable, "output: {output}");
    }
}

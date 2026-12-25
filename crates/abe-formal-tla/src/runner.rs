//! TLC subprocess invocation.
//!
//! The external tool runs as a **restricted subprocess** (ABE-ENG-001 §11):
//! - pinned tool version;
//! - timeout limit;
//! - memory limit;
//! - no network access by default.
//!
//! The invocation form is **not** invented in code: launcher, main class, artifact name, and argument order all come from
//! `tools/tla/tool.lock.json`, and `tests/argv_contract.rs` pins them token by token
//! (QA-002: earlier code treated the property ID as the `-config` file name, inconsistent with the registered manifest,
//! so the tool failed immediately once it was installed).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use abe_core::toolpin::ToolPin;
use abe_core::{Error, Result};
use abe_model::Property;

/// Fallback value when no artifact name is registered (**not** a version declaration, only used to locate the file).
const FALLBACK_ARTIFACT_NAME: &str = "tla2tools.jar";

/// Fallback value when no main class is registered (with the manifest missing, the tool is unavailable anyway).
const FALLBACK_MAIN_CLASS: &str = "tlc2.TLC";

/// Prefix for invariant operators generated from transition invariants in the projected module (consistent with `projector`).
const INVARIANT_PREFIX: &str = "Invariant_";

/// TLC execution outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TlcOutcome {
    /// The property holds.
    Verified,
    /// A counterexample was found.
    CounterexampleFound,
    /// Outcome unknown.
    Unknown,
    /// Timed out.
    Timeout,
    /// Tool error.
    ToolError,
    /// Tool unavailable.
    ToolUnavailable,
}

impl TlcOutcome {
    /// Whether it counts as a pass. **Only** `Verified` is a pass.
    pub fn is_verified(&self) -> bool {
        matches!(self, TlcOutcome::Verified)
    }
}

/// Launch mode.
///
/// The production path is [`TlcLaunch::Pinned`]: `<launcher> -cp <workdir>/<artifact> <main_class> …`,
/// corresponding one-to-one with the `invocation` in `tools/tla/tool.lock.json`.
/// [`TlcLaunch::Direct`] is only for an explicitly given executable (a test double or a local wrapper script);
/// it has no `-cp` prefix, so it **cannot** count as an invocation "aligned with the manifest".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TlcLaunch {
    /// Launch via `<launcher> -cp <jar> <main_class>` according to the registered manifest.
    #[default]
    Pinned,
    /// Execute the given launcher directly (no `-cp` prefix).
    Direct,
}

/// Tool input after `materialize` writes it to disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterializedTla {
    /// The projected `.tla` module.
    pub module: PathBuf,
    /// The `.cfg` configuration paired with the module (the `-config` argument).
    pub config: PathBuf,
}

/// TLC runner.
#[derive(Clone, Debug)]
pub struct TlcRunner {
    /// Launcher executable (the manifest's `launcher` under `Pinned`, i.e. `java`).
    pub binary: String,
    /// Launch mode.
    pub launch: TlcLaunch,
    /// Explicitly specified artifact jar; when `None`, located at `<workdir>/<artifact.name>`.
    pub jar: Option<PathBuf>,
    /// Pinned tool version.
    pub tool_version: String,
    /// Timeout in seconds.
    pub timeout_seconds: u64,
    /// Memory limit (MB).
    pub memory_limit_mb: u64,
    /// Directory where the module is written (`None` uses `abe-formal-tla/` under the system temp directory).
    ///
    /// Tool input must be on disk to be reproducible; the directory affects only the path, not the content checked.
    pub workdir: Option<PathBuf>,
    /// Counterexample archive directory (`None` writes the counterexample only into the report, not to disk).
    pub archive_dir: Option<PathBuf>,
    /// Alternative tool registration manifest (raw JSON) that governs the artifact digest.
    ///
    /// The expected digest of the artifact about to be executed is **always** read from a
    /// registration manifest; the embedded `tools/tla/tool.lock.json` is the default and
    /// the only registration production uses. This override exists so that a *test double*
    /// can register its own artifact — the digest still has to match, it is simply
    /// registered for that artifact.
    pub lock_manifest: Option<String>,
}

impl Default for TlcRunner {
    fn default() -> Self {
        Self {
            // Launcher, main class, and version all come from `tools/tla/tool.lock.json` (ABE-ENG-001 §4, §11):
            // no version string is hard-coded in code, nor is a `tlc2` wrapper script on PATH assumed.
            binary: crate::toolchain::pinned_launcher()
                .unwrap_or("java")
                .to_string(),
            launch: TlcLaunch::Pinned,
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

impl TlcRunner {
    /// Construct a runner that uses the given launcher directly ([`TlcLaunch::Direct`]).
    ///
    /// Supplying a launcher explicitly means the caller owns the launch prefix, so this path does not participate
    /// in the "argv aligned with the manifest" contract; use `TlcRunner::default()` when the contract is required.
    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            launch: TlcLaunch::Direct,
            ..Self::default()
        }
    }

    /// Set the launch mode.
    pub fn with_launch(mut self, launch: TlcLaunch) -> Self {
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
            .unwrap_or_else(|| std::env::temp_dir().join("abe-formal-tla"))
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
    /// `tools/tla/tool.lock.json`.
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
    /// runner from the environment (`ABE_TLA_JAR`) is exactly the artifact an attacker
    /// could replace. The digest therefore comes from the registration manifest
    /// (`tools/tla/tool.lock.json`) and a mismatch refuses the run: an unverified
    /// artifact is never executed, and never reported as a pass.
    pub fn verify_artifact_digest(&self) -> Result<()> {
        let jar = self.jar_path();
        let Some(expected) = self.expected_artifact_digest() else {
            return Err(Error::Other(format!(
                "no sha256 checksum is registered for the TLC artifact {} — the artifact \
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
                "the TLC artifact {} is registered with the unsupported checksum algorithm \
                 '{algorithm}' — only sha256 can be verified here (this is NOT a pass)",
                jar.display()
            )));
        }
        let bytes = std::fs::read(&jar).map_err(|error| {
            Error::Other(format!(
                "the TLC artifact {} cannot be read: {error} (tool unavailable; this is NOT a pass)",
                jar.display()
            ))
        })?;
        let actual = abe_core::Digest::of_bytes(&bytes).as_str().to_string();
        if actual != expected {
            return Err(Error::Other(format!(
                "the TLC artifact {} does not match the registered digest: expected sha256 \
                 {expected}, got {actual} — refusing to execute an unverified artifact \
                 (this is NOT a pass)",
                jar.display()
            )));
        }
        Ok(())
    }

    /// Set the effective JVM heap limit (MB) for this run.
    ///
    /// Corresponding to `-Xmx<heap>M` in `tools/tla/tool.lock.json`: this means "heap limit enforced", not
    /// a "hard process RSS cap" — JVM metaspace/direct buffers/thread stacks are not bound by `-Xmx`.
    pub fn with_memory_limit_mb(mut self, mb: u64) -> Self {
        self.memory_limit_mb = mb;
        self
    }

    /// Set the work directory (a fixed subdirectory of the system temp directory when `workdir` is unset).
    pub fn with_workdir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.workdir = Some(dir.into());
        self
    }

    /// The argument list actually handed to the launcher (including the program name, with no implicit arguments).
    ///
    /// This is the **only** construction point aligned with the `invocation` in `tools/tla/tool.lock.json`:
    /// `run()` builds the `Command` directly from it, and the contract test asserts it, so "tests green" and
    /// "the real invocation form" cannot tell different stories.
    ///
    /// Two arguments deliberately **absent** (QA-002 / QA-003):
    /// - `-deadlock`: TLC's parameter description is "if specified, DO NOT CHECK FOR DEADLOCK".
    ///   Including it makes the `Deadlock reached` branch ABE parses unreachable, and reports a specification with a deadlock
    ///   as "no error". TLC checks deadlocks by default, which is exactly the semantics wanted here.
    /// - `-timeout`: TLC 1.7.4's official parameter list has no such CLI option. The wall-clock timeout is enforced by
    ///   ABE's subprocess supervision (see [`TlcRunner::run`]), with the outcome mapped to `TIMEOUT`;
    ///   stuffing in an unconfirmed token would only make every real run a tool error.
    pub fn command_argv(&self, config: &Path, module: &Path) -> Vec<String> {
        let mut argv = Vec::new();
        match self.launch {
            TlcLaunch::Pinned => {
                let main_class = crate::toolchain::pinned_main_class()
                    .unwrap_or(FALLBACK_MAIN_CLASS)
                    .to_string();
                argv.push(self.binary.clone());
                // ABE-010: expand the registered `-Xmx<heap>M` into the effective heap limit. Its position follows the launcher,
                // before `-cp` -- `java [options] -cp …` is the legal order.
                argv.push(format!("-Xmx{}M", self.memory_limit_mb));
                argv.push("-cp".to_string());
                argv.push(Self::normalize_sep(&self.jar_path().to_string_lossy()));
                argv.push(main_class);
            }
            TlcLaunch::Direct => argv.push(self.binary.clone()),
        }
        argv.push("-config".to_string());
        argv.push(Self::normalize_sep(&config.to_string_lossy()));
        argv.push("-workers".to_string());
        argv.push("1".to_string());
        argv.push(Self::normalize_sep(&module.to_string_lossy()));
        argv
    }

    /// Normalize path separators to `/` so argv tokens match the registered
    /// invocation on every platform (Java accepts `/` on Windows).
    fn normalize_sep(path: &str) -> String {
        path.replace('\\', "/")
    }

    /// Write the tool input to disk (the `.tla` module + its paired `.cfg` configuration).
    ///
    /// The projection is **in-memory text**; TLC can only check files, so it must be written before verification.
    /// `-config` accepts only a configuration file, so the property ID cannot be handed to the tool: the configuration is generated from operators
    /// really defined in the module (see [`tlc_config`]).
    ///
    /// The file name comes from `MODULE <name>` in the module header: TLC/SANY require the file stem to match the root module name;
    /// a mismatching input is rejected during parsing (QA-001). The module header must also equal
    /// the name [`crate::projector::module_name`] computes from the projection id — a mismatch means
    /// the projection and file-name convention have diverged; here we **fail closed** rather than treat a doomed input
    /// as "ready".
    pub fn materialize(
        &self,
        artifact_id: &str,
        content: &str,
        properties: &[Property],
    ) -> std::io::Result<MaterializedTla> {
        let declared = crate::projector::declared_module_name(content).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "the projected module declares no `---- MODULE <name> ----` header; TLC cannot parse it",
            )
        })?;
        let expected = crate::projector::module_name(artifact_id);
        if declared != expected {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "the module declares `{declared}` but the artifact id `{artifact_id}` names it `{expected}`; TLC requires the file stem to match the top level module name"
                ),
            ));
        }

        let dir = self.resolved_workdir();
        std::fs::create_dir_all(&dir)?;
        let module = dir.join(format!("{declared}.tla"));
        std::fs::write(&module, content)?;
        let config = dir.join(format!("{declared}.cfg"));
        std::fs::write(&config, tlc_config(content, properties))?;
        Ok(MaterializedTla { module, config })
    }

    /// Run TLC (the wall-clock timeout is supervised by ABE; the tool has no timeout parameter).
    ///
    /// When the tool is unavailable, return `ToolUnavailable`, **not** a pass.
    ///
    /// `timeout_seconds` is supplied by the caller: resource limits must be fixed during execution (ABE-ENG-001 §11).
    pub fn run(
        &self,
        module_path: &Path,
        config_path: &Path,
        timeout_seconds: u64,
    ) -> Result<(TlcOutcome, String)> {
        if !module_path.exists() {
            return Err(Error::Other(format!(
                "tla module {} does not exist",
                module_path.display()
            )));
        }
        if !config_path.exists() {
            return Err(Error::Other(format!(
                "tla config {} does not exist",
                config_path.display()
            )));
        }
        // Fail closed **before** anything is executed: under the pinned launch the
        // artifact handed to the JVM must be the registered one. A jar supplied from
        // the environment (`ABE_TLA_JAR`) is exactly the artifact that could have been
        // replaced, so its digest is verified against the lock manifest first
        // (ABE-AUD-005 R1.0, Issue #78). The direct launch mode passes no jar to the
        // launcher, so there is no registered artifact to verify there.
        if self.launch == TlcLaunch::Pinned {
            self.verify_artifact_digest()?;
        }
        let argv = self.command_argv(config_path, module_path);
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
            return Ok((TlcOutcome::Timeout, detail));
        }

        let mut combined = supervised.combined();
        if supervised.truncated {
            combined.push_str("\n[abe: the captured output was truncated at the configured limit]");
        }

        let outcome = if combined.contains("Model checking completed. No error has been found") {
            TlcOutcome::Verified
        } else if combined.contains("Error: Invariant")
            || combined.contains("Deadlock reached")
            || combined.contains("Behavior reachable")
        {
            TlcOutcome::CounterexampleFound
        } else {
            // No longer classify with a bare `contains("timeout")`: variable names, comments, and error
            // text in the model can all contain this word; reading it as TIMEOUT would turn "tool error" into
            // "timeout" (a distorted conclusion that is still not a pass, but misleadingly diagnosed). The wall-clock timeout is supervised
            // by ABE itself; the branch that kills the child gives `Timeout` directly, without relying on tool
            // output wording; an unrecognised timeout hint in tool output is treated as `ToolError`
            // — neither is a pass, so the safety direction is the same.
            TlcOutcome::ToolError
        };

        Ok((outcome, combined))
    }

    /// Whether the tool is available.
    ///
    /// Under `Pinned`, "available" requires two things at once: the registered launcher runs, **and**
    /// the registered artifact jar is actually in the work directory. Probing only `java` would report "JVM present, no jar"
    /// as available, inevitably leading to a tool error — that would disguise unavailability as verifiability.
    pub fn is_available(&self) -> bool {
        match self.launch {
            TlcLaunch::Pinned => {
                let jar = self.jar_path();
                let jar_ok = jar
                    .metadata()
                    .map(|meta| meta.is_file() && meta.len() > 0)
                    .unwrap_or(false);
                // `java -version` exits 0; `-help` is not a valid argument on some launchers.
                jar_ok && launcher_answers(&self.binary, "-version")
            }
            // Direct launchers (`tlc2`, wrapper scripts) keep using the `-help` probe.
            TlcLaunch::Direct => launcher_answers(&self.binary, "-help"),
        }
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

/// Operator names defined in the module (in order of appearance, deduplicated).
fn operator_names(module: &str) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    for line in module.lines() {
        let trimmed = line.trim();
        let Some((name, _)) = trimmed.split_once(" ==") else {
            continue;
        };
        let name = name.trim_end();
        let valid = !name.is_empty()
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            && !name.starts_with(|ch: char| ch.is_ascii_digit());
        if valid && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Derive the TLC configuration file (`.cfg`) from the projected module.
///
/// Hard constraints (ABE-ENG-001 §8.3, §11):
/// - `-config` accepts only a **configuration file**; passing a property ID as a file name just yields a tool error;
/// - the configuration references only operators **really defined** in the module (`Spec` / `Invariant_*`), with no invented checkpoints;
/// - properties projected as verbatim text lines (not yet projected as checkable operators, see the E3-02 QA-001 follow-up card)
///   are explicitly declared in the configuration as "not referenced by this configuration", rather than pretending they were checked just because they exist.
pub fn tlc_config(module: &str, properties: &[Property]) -> String {
    let defined = operator_names(module);
    let mut config = String::new();
    config.push_str("\\* Generated by abe-formal-tla from the projected module; do not edit.\n");
    if !properties.is_empty() {
        let listed = properties
            .iter()
            .map(|property| {
                format!(
                    "{} [{}]",
                    property.property_id,
                    property.property_type.as_deref().unwrap_or("unspecified")
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        config.push_str(&format!("\\* Selected properties: {listed}\n"));
        config.push_str(
            "\\* Properties are projected as literal text lines, not as operators: this configuration does not reference them.\n",
        );
    }

    if defined.contains(&"Spec") {
        config.push_str("SPECIFICATION Spec\n");
    } else {
        if defined.contains(&"Init") {
            config.push_str("INIT Init\n");
        }
        if defined.contains(&"Next") {
            config.push_str("NEXT Next\n");
        }
    }

    for name in defined
        .iter()
        .filter(|name| name.starts_with(INVARIANT_PREFIX))
    {
        config.push_str(&format!("INVARIANT {name}\n"));
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    fn property(id: &str, kind: &str) -> Property {
        Property {
            property_id: id.to_string(),
            name: id.to_string(),
            expression: "TRUE".to_string(),
            property_type: Some(kind.to_string()),
        }
    }

    const MODULE: &str = "\
---- MODULE tla_pkg_tool_agent ----
States == {\"S1\"}
Invariant_TR_1_1 == TRUE \\* IR invariant
Invariant_TR_2_1 == TRUE \\* IR invariant
VARIABLE state
vars == <<state>>
Init == state \\in States
Next == /\\ state' \\in States
Spec == Init /\\ [][Next]_vars
====
";

    #[test]
    fn config_references_the_module_not_the_property_id() {
        let config = tlc_config(MODULE, &[property("P-default", "invariant")]);
        assert!(config.contains("SPECIFICATION Spec"), "got:\n{config}");
        assert!(
            config.contains("INVARIANT Invariant_TR_1_1"),
            "every projected invariant must be checked, got:\n{config}"
        );
        assert!(config.contains("INVARIANT Invariant_TR_2_1"));
        assert!(
            !config.contains("INVARIANT P-default"),
            "the property id must not be used as a cfg file or invariant name, got:\n{config}"
        );
        // The property body is still verbatim text: the configuration must explicitly declare it is not referenced, rather than pretending it was checked.
        assert!(config.contains("does not reference them"), "got:\n{config}");
    }

    #[test]
    fn config_falls_back_to_init_and_next_without_a_spec_operator() {
        let module = "---- MODULE M ----\nInit == TRUE\nNext == TRUE\n====\n";
        let config = tlc_config(module, &[]);
        assert!(config.contains("INIT Init"), "got:\n{config}");
        assert!(config.contains("NEXT Next"), "got:\n{config}");
        assert!(!config.contains("SPECIFICATION"), "got:\n{config}");
        assert!(!config.contains("INVARIANT"), "got:\n{config}");
    }

    #[test]
    fn config_is_deterministic_for_the_same_module() {
        let first = tlc_config(MODULE, &[property("P-default", "invariant")]);
        let second = tlc_config(MODULE, &[property("P-default", "invariant")]);
        assert_eq!(first, second);
    }

    #[test]
    fn operator_scan_ignores_non_definition_lines() {
        let names = operator_names("a == 1\n  b == 2\nnot a definition\n");
        assert_eq!(names, vec!["a", "b"]);
    }

    /// Every checkpoint in the configuration must be an operator **really defined** by the module (QA-R2-003).
    /// Phantom names (e.g. treating a property ID as an operator name) make TLC fail during parsing, or worse:
    /// make "an entry in the configuration" misread as "the property was checked".
    #[test]
    fn config_references_only_operators_the_module_defines() {
        let module = "\
---- MODULE tla_pkg_tool_agent ----
States == {\"S1\"}
VARIABLE state
vars == <<state>>
Init == state \\in States
Next == \\E a \\in Actions: state' \\in States
Spec == Init /\\ [][Next]_vars
====
";
        let config = tlc_config(module, &[property("P-default", "invariant")]);
        let defined = operator_names(module);
        let mut checked = 0;
        for line in config.lines().filter(|line| !line.starts_with('\\')) {
            let trimmed = line.trim();
            for keyword in ["SPECIFICATION", "INVARIANT", "INIT", "NEXT"] {
                let Some(name) = trimmed.strip_prefix(keyword).map(str::trim) else {
                    continue;
                };
                assert!(
                    defined.contains(&name),
                    "`{keyword} {name}` is not an operator the module defines ({defined:?}); \
                     the configuration must not invent checkpoints, cfg:\n{config}"
                );
                checked += 1;
            }
        }
        assert!(
            checked > 0,
            "the configuration must reference at least one operator"
        );
        assert!(
            !defined.contains(&"Invariant_TR_1_1"),
            "sanity: this module defines no invariant operator"
        );
        assert!(
            !config.lines().any(|line| line.starts_with("INVARIANT")),
            "a module without invariant operators must not get an INVARIANT entry, cfg:\n{config}"
        );
    }

    /// When the module **does** define an invariant operator, the configuration must list it in `INVARIANT`;
    /// the same `tlc_config` gives a conclusion consistent with the real definitions on both kinds of module.
    #[test]
    fn config_checks_every_invariant_operator_the_module_defines() {
        let module = "\
---- MODULE m ----
Invariant_TR_1_1 == TRUE
Init == TRUE
Next == TRUE
====
";
        let config = tlc_config(module, &[]);
        assert!(
            config.contains("INVARIANT Invariant_TR_1_1"),
            "got:\n{config}"
        );
        assert!(config.contains("INIT Init"), "got:\n{config}");
        assert!(config.contains("NEXT Next"), "got:\n{config}");
    }

    #[test]
    fn pinned_argv_uses_the_registered_jar_and_config_path() {
        let workdir = PathBuf::from("/tmp/abe-argv-unit");
        let runner = TlcRunner::default().with_workdir(&workdir);
        let config = workdir.join("tla_pkg.cfg");
        let module = workdir.join("tla_pkg.tla");
        let argv = runner.command_argv(&config, &module);
        let norm = |p: &Path| p.to_string_lossy().replace('\\', "/");
        assert_eq!(
            argv,
            vec![
                "java".to_string(),
                format!("-Xmx{}M", runner.memory_limit_mb),
                "-cp".to_string(),
                norm(&workdir.join("tla2tools.jar")),
                "tlc2.TLC".to_string(),
                "-config".to_string(),
                norm(&config),
                "-workers".to_string(),
                "1".to_string(),
                norm(&module),
            ]
        );
        // `-deadlock` in TLC means "do not check for deadlock", and `-timeout` is not a TLC 1.7.4
        // CLI option: neither may appear in a real invocation (QA-002 / QA-003).
        assert!(!argv.contains(&"-deadlock".to_string()));
        assert!(!argv.contains(&"-timeout".to_string()));
    }

    #[test]
    fn explicit_jar_overrides_the_workdir_artifact() {
        let runner = TlcRunner::default()
            .with_workdir("/tmp/abe-argv-unit")
            .with_jar("/opt/tla/tla2tools.jar");
        assert_eq!(runner.jar_path(), PathBuf::from("/opt/tla/tla2tools.jar"));
        let argv = runner.command_argv(Path::new("/tmp/x.cfg"), Path::new("/tmp/x.tla"));
        assert_eq!(argv[3], "/opt/tla/tla2tools.jar");
    }

    #[test]
    fn direct_launcher_argv_has_no_classpath_prefix() {
        let runner = TlcRunner::new("/usr/local/bin/tlc2");
        let argv = runner.command_argv(Path::new("/tmp/x.cfg"), Path::new("/tmp/x.tla"));
        assert_eq!(argv[0], "/usr/local/bin/tlc2");
        assert!(!argv.contains(&"-cp".to_string()));
        assert_eq!(argv[1], "-config");
    }

    #[test]
    fn materialize_names_the_file_after_the_declared_module() {
        let dir = std::env::temp_dir().join(format!("abe-tla-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let runner = TlcRunner::default().with_workdir(&dir);
        let artifact_id = "tla:pkg:tool-agent";

        let materialized = runner
            .materialize(artifact_id, MODULE, &[property("P-default", "invariant")])
            .expect("materialize names the file after the module header");
        assert_eq!(
            materialized.module.file_stem().and_then(|s| s.to_str()),
            Some("tla_pkg_tool_agent"),
            "the file stem must be the sanitized projection id, got {:?}",
            materialized.module
        );
        assert_eq!(
            crate::projector::declared_module_name(MODULE),
            Some("tla_pkg_tool_agent")
        );
        assert_eq!(
            crate::projector::module_name(artifact_id),
            "tla_pkg_tool_agent"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn materialize_rejects_a_module_name_that_disagrees_with_the_artifact_id() {
        let dir = std::env::temp_dir().join(format!("abe-tla-mismatch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let runner = TlcRunner::default().with_workdir(&dir);
        // The module header is reverted to `ABehavior` (the pre-QA-001 form): TLC rejects parsing because the file name and module name
        // disagree, so this must fail closed rather than write the file to disk.
        let stale = MODULE.replace("tla_pkg_tool_agent", "ABehavior");
        let error = runner
            .materialize("tla:pkg:tool-agent", &stale, &[])
            .expect_err("a module name that does not match the artifact id must be rejected");
        assert!(
            error
                .to_string()
                .contains("TLC requires the file stem to match"),
            "got: {error}"
        );
        assert!(!dir.join("ABehavior.tla").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pinned_availability_requires_both_launcher_and_jar() {
        let dir = std::env::temp_dir().join(format!("abe-tla-avail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");

        let mut runner = TlcRunner::default().with_workdir(&dir);
        // Portable no-op launcher that exits 0 on `-version` (`/bin/true` is
        // Unix-only; on Windows a `.bat` is used instead).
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
    /// (`ABE_TLA_JAR`) was executed without any verification: the digest was only
    /// verified by the CI workflow, so a locally supplied jar ran unverified.
    #[test]
    fn the_default_registration_refuses_an_unregistered_artifact() {
        let dir = std::env::temp_dir().join(format!("abe-tla-digest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");

        let runner = TlcRunner::default().with_workdir(&dir);
        // A placeholder artifact is not the registered TLC jar.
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
        let dir = std::env::temp_dir().join(format!("abe-tla-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");

        let runner = TlcRunner::default().with_workdir(&dir);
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
        let dir = std::env::temp_dir().join(format!("abe-tla-double-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");

        let bytes = b"test double artifact";
        let runner = TlcRunner::default().with_workdir(&dir);
        std::fs::write(runner.jar_path(), bytes).expect("write test double");
        assert!(
            runner.verify_artifact_digest().is_err(),
            "the unregistered test double must be refused"
        );

        let digest = abe_core::Digest::of_bytes(bytes).as_str().to_string();
        let manifest = format!(
            r#"{{"schema":"abe.toolpin/v1","tool_id":"tlc-test-double","tool_name":"TLC test double","launcher":"java","version":"1.7.4","artifact":{{"name":"tla2tools.jar","url":"file:///test-double/tla2tools.jar","checksum":{{"algorithm":"sha256","value":"{digest}"}}}}}}"#
        );
        let runner = runner.with_lock_manifest(manifest);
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
}

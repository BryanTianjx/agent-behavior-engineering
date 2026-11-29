//! Alloy Analyzer 子进程调用。
//!
//! 调用形式**不**在代码里自成一套：启动器、产物名与参数顺序都来自
//! `tools/alloy/tool.lock.json`，并由 `tests/argv_contract.rs` 逐 token 钉住
//! （QA-002：此前代码把模型路径直接放在 `-jar` 之后，java 会把 `.als` 当成 jar
//! 并报 `Unable to access jarfile`）。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use abe_core::{Error, Result};

/// 未登记产物名时的回退值（**不是**版本声明，仅用于定位文件）。
const FALLBACK_ARTIFACT_NAME: &str = "org.alloytools.alloy.dist.jar";

/// 启动方式。
///
/// 生产路径是 [`AlloyLaunch::Pinned`]：`<launcher> -jar <workdir>/<artifact> <model.als>`，
/// 与 `tools/alloy/tool.lock.json` 的 `invocation` 一一对应。
/// [`AlloyLaunch::Direct`] 只用于显式给定的可执行文件（测试替身、本地包装脚本），
/// 没有 `-jar` 前缀，因此**不能**被当作「与清单对齐」的调用。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlloyLaunch {
    /// 按登记清单用 `<launcher> -jar <artifact>` 启动。
    #[default]
    Pinned,
    /// 直接执行给定启动器（只把模型路径交给它）。
    Direct,
}

/// Alloy 执行结论。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AlloyOutcome {
    /// 找到实例。
    Satisfiable,
    /// 未找到实例（反例）。
    Unsatisfiable,
    /// 结论未知。
    Unknown,
    /// 超时。
    Timeout,
    /// 工具错误。
    ToolError,
    /// 工具不可用。
    ToolUnavailable,
}

/// Alloy 运行器。
#[derive(Clone, Debug)]
pub struct AlloyRunner {
    /// 启动器可执行文件（`Pinned` 时是登记清单的 `launcher`，即 `java`）。
    pub binary: String,
    /// 启动方式。
    pub launch: AlloyLaunch,
    /// 显式指定的产物 jar；`None` 时按 `<workdir>/<artifact.name>` 定位。
    pub jar: Option<PathBuf>,
    /// 锁定的工具版本。
    pub tool_version: String,
    /// 超时秒数。
    pub timeout_seconds: u64,
    /// 模型落盘目录（`None` 时使用系统临时目录下的 `abe-formal-alloy/`）。
    pub workdir: Option<PathBuf>,
    /// 反例归档目录（`None` 时只把反例写进报告，不落盘）。
    pub archive_dir: Option<PathBuf>,
}

impl Default for AlloyRunner {
    fn default() -> Self {
        Self {
            // 启动器、产物与版本都来自 `tools/alloy/tool.lock.json`（ABE-ENG-001 §4、§11），
            // 不在代码里写死版本字符串。
            binary: crate::toolchain::pinned_launcher()
                .unwrap_or("java")
                .to_string(),
            launch: AlloyLaunch::Pinned,
            jar: None,
            tool_version: crate::toolchain::pinned_version()
                .unwrap_or(crate::toolchain::UNREGISTERED_VERSION)
                .to_string(),
            timeout_seconds: 60,
            workdir: None,
            archive_dir: None,
        }
    }
}

impl AlloyRunner {
    /// 构造运行器，直接使用给定启动器（[`AlloyLaunch::Direct`]）。
    ///
    /// 显式给出启动器意味着调用方自己负责启动前缀，因此该路径不参与
    /// 「argv 与登记清单一致」的契约；需要契约保证时用 `AlloyRunner::default()`。
    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            launch: AlloyLaunch::Direct,
            ..Self::default()
        }
    }

    /// 设置启动方式。
    pub fn with_launch(mut self, launch: AlloyLaunch) -> Self {
        self.launch = launch;
        self
    }

    /// 显式指定产物 jar（覆盖 `<workdir>/<artifact.name>`）。
    pub fn with_jar(mut self, jar: impl Into<PathBuf>) -> Self {
        self.jar = Some(jar.into());
        self
    }

    /// 产物 jar 路径：`with_jar` 优先，否则是登记产物名在本次工作目录下的路径。
    pub fn jar_path(&self) -> PathBuf {
        if let Some(jar) = &self.jar {
            return jar.clone();
        }
        let artifact = crate::toolchain::pinned_artifact_name().unwrap_or(FALLBACK_ARTIFACT_NAME);
        self.resolved_workdir().join(artifact)
    }

    /// 本次生效的工作目录（`workdir` 未设置时用系统临时目录下的固定子目录）。
    fn resolved_workdir(&self) -> PathBuf {
        self.workdir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("abe-formal-alloy"))
    }

    /// 设置反例归档目录。
    pub fn with_archive_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.archive_dir = Some(dir.into());
        self
    }

    /// 设置模型落盘目录。
    pub fn with_workdir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.workdir = Some(dir.into());
        self
    }

    /// 实际交给启动器的参数表（含程序名，不含任何隐式参数）。
    ///
    /// 这是与 `tools/alloy/tool.lock.json` 的 `invocation` 对齐的**唯一**构造点：
    /// `run()` 直接用它拼 `Command`，契约用例也断言它。
    pub fn command_argv(&self, model: &Path) -> Vec<String> {
        let model = model.to_string_lossy().to_string();
        match self.launch {
            AlloyLaunch::Pinned => vec![
                self.binary.clone(),
                "-jar".to_string(),
                self.jar_path().to_string_lossy().to_string(),
                model,
            ],
            AlloyLaunch::Direct => vec![self.binary.clone(), model],
        }
    }

    /// 把投影模型落盘，返回可执行路径。
    ///
    /// Analyzer 只能读文件；投影内容是内存中的文本，校验前先落盘。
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

    /// 工具是否可用。
    ///
    /// `Pinned` 模式下「可用」必须同时满足两件事：登记的启动器能跑起来，**且**
    /// 登记的产物 jar 真的在工作目录里。只探测 `java` 会把「有 JVM、没 jar」
    /// 说成可用，随后必然得到工具错误——那等于把不可用伪装成可验证。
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

    /// 运行 Analyzer。
    ///
    /// `timeout_seconds` 由调用方给定：墙钟超时由 ABE 强制执行（ABE-ENG-001 §11），
    /// 超时返回 `Timeout`，**不得**当作通过。
    pub fn run(&self, model_path: &Path, timeout_seconds: u64) -> Result<(AlloyOutcome, String)> {
        if !model_path.exists() {
            return Err(Error::Other(format!(
                "alloy model {} does not exist",
                model_path.display()
            )));
        }
        let argv = self.command_argv(model_path);
        let mut child = Command::new(&argv[0])
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                Error::Other(format!(
                    "cannot execute alloy analyzer `{}`: {e} (tool unavailable; this is NOT a pass)",
                    self.binary
                ))
            })?;

        let deadline = Instant::now() + Duration::from_secs(timeout_seconds.max(1));
        let timed_out = loop {
            match child.try_wait() {
                Ok(Some(_)) => break false,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    break true;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(25)),
                Err(error) => {
                    return Err(Error::Other(format!(
                        "cannot supervise alloy analyzer `{}`: {error}",
                        self.binary
                    )))
                }
            }
        };

        if timed_out {
            // 杀死后**不**读取管道：工具可能派生仍持有管道的子进程，
            // 阻塞读会让「超时」变成实际等待。超时本身即结论。
            let _ = child.wait();
            return Ok((
                AlloyOutcome::Timeout,
                format!("killed after the {timeout_seconds}s wall-clock limit"),
            ));
        }

        let output = child
            .wait_with_output()
            .map_err(|e| Error::Other(format!("cannot read alloy output: {e}")))?;
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        let outcome = if combined.contains("No counterexample found") {
            AlloyOutcome::Unsatisfiable
        } else if combined.contains("Counterexample found") || combined.contains("Instance found") {
            AlloyOutcome::Satisfiable
        } else if combined.to_lowercase().contains("timeout") {
            AlloyOutcome::Timeout
        } else {
            AlloyOutcome::ToolError
        };
        Ok((outcome, combined))
    }
}

/// 启动器是否对探测参数给出成功退出码。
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

    #[test]
    fn pinned_argv_puts_the_jar_after_dash_jar_and_the_model_last() {
        let workdir = PathBuf::from("/tmp/abe-alloy-argv");
        let runner = AlloyRunner::default().with_workdir(&workdir);
        let model = workdir.join("alloy_pkg.als");
        assert_eq!(
            runner.command_argv(&model),
            vec![
                "java".to_string(),
                "-jar".to_string(),
                workdir
                    .join("org.alloytools.alloy.dist.jar")
                    .to_string_lossy()
                    .to_string(),
                model.to_string_lossy().to_string(),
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
        assert_eq!(argv[2], "/opt/alloy/alloy.jar");
        assert_eq!(argv[3], "/tmp/m.als");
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
        // `/bin/true` 对 `-version` 退出 0，用来把「启动器可用」与「产物存在」
        // 两个条件分开验证。
        runner.binary = "/bin/true".to_string();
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
}

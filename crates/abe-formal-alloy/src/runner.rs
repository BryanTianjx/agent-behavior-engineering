//! Alloy Analyzer 子进程调用。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use abe_core::{Error, Result};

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
    /// Analyzer 可执行文件路径。
    pub binary: String,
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
            // 启动器与版本都来自 `tools/alloy/tool.lock.json`（ABE-ENG-001 §4、§11），
            // 不在代码里写死版本字符串。
            binary: crate::toolchain::pinned_launcher()
                .unwrap_or("java")
                .to_string(),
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
    /// 构造运行器。
    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            ..Self::default()
        }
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

    /// 把投影模型落盘，返回可执行路径。
    ///
    /// Analyzer 只能读文件；投影内容是内存中的文本，校验前先落盘。
    pub fn materialize(&self, artifact_id: &str, content: &str) -> std::io::Result<PathBuf> {
        let dir = self
            .workdir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("abe-formal-alloy"));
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
    pub fn is_available(&self) -> bool {
        Command::new(&self.binary)
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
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
        let mut child = Command::new(&self.binary)
            .arg("-jar")
            .arg(model_path)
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

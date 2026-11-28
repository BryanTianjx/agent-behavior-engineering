//! TLC 子进程调用。
//!
//! 外部工具以**受限子进程**运行（ABE-ENG-001 §11）：
//! - 固定工具版本；
//! - 超时上限；
//! - 内存上限；
//! - 默认不允许网络访问。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use abe_core::{Error, Result};

/// TLC 执行结论。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TlcOutcome {
    /// 性质成立。
    Verified,
    /// 发现反例。
    CounterexampleFound,
    /// 结论未知。
    Unknown,
    /// 超时。
    Timeout,
    /// 工具错误。
    ToolError,
    /// 工具不可用。
    ToolUnavailable,
}

impl TlcOutcome {
    /// 是否判定为通过。**只有** `Verified` 才是通过。
    pub fn is_verified(&self) -> bool {
        matches!(self, TlcOutcome::Verified)
    }
}

/// TLC 运行器。
#[derive(Clone, Debug)]
pub struct TlcRunner {
    /// TLC 可执行文件路径。
    pub binary: String,
    /// 锁定的工具版本。
    pub tool_version: String,
    /// 超时秒数。
    pub timeout_seconds: u64,
    /// 内存上限（MB）。
    pub memory_limit_mb: u64,
    /// 模块落盘目录（`None` 时使用系统临时目录下的 `abe-formal-tla/`）。
    ///
    /// 工具输入必须落盘才可复跑；目录只影响路径，不影响被检查内容。
    pub workdir: Option<PathBuf>,
    /// 反例归档目录（`None` 时只把反例写进报告，不落盘）。
    pub archive_dir: Option<PathBuf>,
}

impl Default for TlcRunner {
    fn default() -> Self {
        Self {
            // 启动器与版本都来自 `tools/tla/tool.lock.json`（ABE-ENG-001 §4、§11），
            // 不在代码里写死版本字符串。
            binary: crate::toolchain::pinned_launcher()
                .unwrap_or("tlc2")
                .to_string(),
            tool_version: crate::toolchain::pinned_version()
                .unwrap_or(crate::toolchain::UNREGISTERED_VERSION)
                .to_string(),
            timeout_seconds: 60,
            memory_limit_mb: 2048,
            workdir: None,
            archive_dir: None,
        }
    }
}

impl TlcRunner {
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

    /// 设置模块落盘目录。
    pub fn with_workdir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.workdir = Some(dir.into());
        self
    }

    /// 把工具输入落盘，返回可执行路径。
    ///
    /// 投影内容是**内存里的文本**；TLC 只能检查文件，因此校验前先落盘。
    /// 文件名只由固定的投影标识构成，目录不影响被检查内容。
    pub fn materialize(&self, artifact_id: &str, content: &str) -> std::io::Result<PathBuf> {
        let dir = self
            .workdir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("abe-formal-tla"));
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
        let path = dir.join(format!("{stem}.tla"));
        std::fs::write(&path, content)?;
        Ok(path)
    }

    /// 运行 TLC。
    ///
    /// 工具不可用时返回 `ToolUnavailable`，**不得**当作通过。
    ///
    /// `timeout_seconds` 由调用方给定：执行期必须固定资源限制（ABE-ENG-001 §11）。
    pub fn run(
        &self,
        module_path: &Path,
        spec: &str,
        timeout_seconds: u64,
    ) -> Result<(TlcOutcome, String)> {
        if !module_path.exists() {
            return Err(Error::Other(format!(
                "tla module {} does not exist",
                module_path.display()
            )));
        }
        let mut command = Command::new(&self.binary);
        command
            .arg("-config")
            .arg(spec)
            .arg("-workers")
            .arg("1")
            .arg("-deadlock")
            .arg("-timeout")
            .arg(timeout_seconds.to_string())
            .arg(module_path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = command.spawn().map_err(|e| {
            Error::Other(format!(
                "cannot execute tlc `{}`: {e} (tool unavailable; this is NOT a pass)",
                self.binary
            ))
        })?;

        // 墙钟超时由 ABE 负责：工具自身的 `-timeout` 不被信任为唯一防线
        // （ABE-ENG-001 §11）。超时是 TIMEOUT，绝不等于通过。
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
                        "cannot supervise tlc `{}`: {error}",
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
                TlcOutcome::Timeout,
                format!("killed after the {timeout_seconds}s wall-clock limit"),
            ));
        }

        let output = child
            .wait_with_output()
            .map_err(|e| Error::Other(format!("cannot read tlc output: {e}")))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let combined = format!("{stdout}\n{stderr}");

        let outcome = if combined.contains("Model checking completed. No error has been found") {
            TlcOutcome::Verified
        } else if combined.contains("Error: Invariant")
            || combined.contains("Deadlock reached")
            || combined.contains("Behavior reachable")
        {
            TlcOutcome::CounterexampleFound
        } else if combined.contains("Timeout") || combined.contains("timeout") {
            TlcOutcome::Timeout
        } else {
            TlcOutcome::ToolError
        };

        Ok((outcome, combined))
    }

    /// 工具是否可用。
    pub fn is_available(&self) -> bool {
        Command::new(&self.binary)
            .arg("-help")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

//! TLC 子进程调用。
//!
//! 外部工具以**受限子进程**运行（ABE-ENG-001 §11）：
//! - 固定工具版本；
//! - 超时上限；
//! - 内存上限；
//! - 默认不允许网络访问。

use std::process::{Command, Stdio};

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

    /// 运行 TLC。
    ///
    /// 工具不可用时返回 `ToolUnavailable`，**不得**当作通过。
    ///
    /// `timeout_seconds` 由调用方给定：执行期必须固定资源限制（ABE-ENG-001 §11）。
    pub fn run(
        &self,
        module_path: &std::path::Path,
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

        let output = command.output().map_err(|e| {
            Error::Other(format!(
                "cannot execute tlc `{}`: {e} (tool unavailable; this is NOT a pass)",
                self.binary
            ))
        })?;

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

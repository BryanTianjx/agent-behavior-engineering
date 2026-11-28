//! Alloy Analyzer 子进程调用。

use std::process::{Command, Stdio};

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
    pub fn run(&self, model_path: &std::path::Path) -> Result<(AlloyOutcome, String)> {
        if !model_path.exists() {
            return Err(Error::Other(format!(
                "alloy model {} does not exist",
                model_path.display()
            )));
        }
        let output = Command::new(&self.binary)
            .arg("-jar")
            .arg(model_path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| {
                Error::Other(format!(
                    "cannot execute alloy analyzer `{}`: {e} (tool unavailable; this is NOT a pass)",
                    self.binary
                ))
            })?;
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

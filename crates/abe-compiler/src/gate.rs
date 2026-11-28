//! 编译门禁。
//!
//! ABE-ENG-001 §3.1 步骤 5：**未通过门禁不得标记为 release-ready**。

use serde::{Deserialize, Serialize};

use abe_diagnostics::Diagnostic;

/// 门禁判定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateDecision {
    /// 允许发布。
    Allow,
    /// 拒绝发布。
    Deny,
}

/// 编译门禁。
#[derive(Clone, Debug)]
pub struct CompilationGate {
    /// 是否强制要求验证通过。
    pub require_validation_passed: bool,
    /// 是否强制要求 schema / semantic 验证报告存在。
    pub require_reports: bool,
}

impl Default for CompilationGate {
    fn default() -> Self {
        Self {
            require_validation_passed: true,
            require_reports: true,
        }
    }
}

impl CompilationGate {
    /// 判定门禁。
    ///
    /// 关键规则：**UNKNOWN / 缺少验证报告绝不放行**（fail-closed）。
    pub fn evaluate(
        &self,
        validation_passed: Option<bool>,
        diagnostics: &[Diagnostic],
    ) -> (GateDecision, Vec<String>) {
        let mut reasons = Vec::new();
        let mut blocking = false;

        match validation_passed {
            Some(true) => {}
            Some(false) => {
                blocking = true;
                reasons.push("validation did not pass".to_string());
            }
            None => {
                if self.require_validation_passed {
                    blocking = true;
                    reasons.push("validation result is missing (fail-closed)".to_string());
                }
            }
        }

        if self.require_reports && validation_passed.is_none() {
            blocking = true;
        }

        let error_count = diagnostics.iter().filter(|d| d.is_blocking()).count();
        if error_count > 0 {
            blocking = true;
            reasons.push(format!("{error_count} blocking diagnostic(s) present"));
        }

        if blocking {
            (GateDecision::Deny, reasons)
        } else {
            (GateDecision::Allow, reasons)
        }
    }
}

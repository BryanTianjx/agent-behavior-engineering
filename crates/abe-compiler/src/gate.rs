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
            // 缺报告同样是「缺证据」：Deny 必须带可定位理由，否则空 reasons 会被读成
            // 「无阻断原因」（ABE-ENG-001 §10 禁止用空报告掩盖错误状态）。
            reasons.push("validation reports are missing (require_reports)".to_string());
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

#[cfg(test)]
mod tests {
    use super::*;
    use abe_diagnostics::{DiagnosticCategory, DiagnosticCode};

    /// 只强制「验证通过」、不强制报告的严格门禁 —— 用于把 `require_reports` 从
    /// fail-closed 判定里隔离出来，否则两条规则会互相掩盖。
    fn validation_only_gate() -> CompilationGate {
        CompilationGate {
            require_validation_passed: true,
            require_reports: false,
        }
    }

    fn blocking_diagnostic(message: &str) -> Diagnostic {
        Diagnostic::error(
            DiagnosticCode::new(DiagnosticCategory::Semantic, 2),
            message.to_string(),
        )
        .build()
    }

    fn warning_diagnostic(message: &str) -> Diagnostic {
        Diagnostic::warning(
            DiagnosticCode::new(DiagnosticCategory::Semantic, 3),
            message.to_string(),
        )
        .build()
    }

    #[test]
    fn default_gate_requires_validation_and_reports() {
        let gate = CompilationGate::default();
        assert!(
            gate.require_validation_passed && gate.require_reports,
            "默认门禁必须是 fail-closed：验证通过 + 报告存在都强制"
        );
    }

    #[test]
    fn approved_validation_without_diagnostics_allows() {
        let (decision, reasons) = CompilationGate::default().evaluate(Some(true), &[]);
        assert_eq!(decision, GateDecision::Allow);
        assert!(reasons.is_empty(), "放行不应产生门禁理由：{reasons:?}");
    }

    #[test]
    fn failed_validation_denies_with_locatable_reason() {
        // 敏感性锚点：删掉 `Some(false) => blocking = true` 后本例必须变红。
        let (decision, reasons) = CompilationGate::default().evaluate(Some(false), &[]);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(reasons, vec!["validation did not pass".to_string()]);
    }

    #[test]
    fn missing_validation_denies_when_required() {
        // fail-closed 核心断言：验证结果缺失 ⇒ 拒绝。
        // 敏感性锚点：把 `if self.require_validation_passed` 取反后本例必须变红。
        let (decision, reasons) = validation_only_gate().evaluate(None, &[]);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(
            reasons,
            vec!["validation result is missing (fail-closed)".to_string()],
            "缺验证结果的 Deny 必须逐字指出 fail-closed 原因"
        );
    }

    #[test]
    fn missing_validation_denies_with_default_gate_for_both_reasons() {
        let (decision, reasons) = CompilationGate::default().evaluate(None, &[]);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(
            reasons,
            vec![
                "validation result is missing (fail-closed)".to_string(),
                "validation reports are missing (require_reports)".to_string(),
            ],
            "缺验证时两条强制项都未满足，理由必须逐条可定位"
        );
    }

    #[test]
    fn missing_reports_alone_denies_with_non_empty_reason() {
        // `require_validation_passed = false` 时仍可能因缺报告被拒 —— 这是
        // 「缺证据不得判定成功」的另一条腿，Deny 也必须给出理由。
        let gate = CompilationGate {
            require_validation_passed: false,
            require_reports: true,
        };
        let (decision, reasons) = gate.evaluate(None, &[]);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(
            reasons,
            vec!["validation reports are missing (require_reports)".to_string()],
            "仅因缺报告而 Deny 时不得返回空 reasons"
        );
    }

    #[test]
    fn missing_validation_allows_only_when_nothing_is_required() {
        let gate = CompilationGate {
            require_validation_passed: false,
            require_reports: false,
        };
        let (decision, reasons) = gate.evaluate(None, &[]);
        assert_eq!(decision, GateDecision::Allow);
        assert!(reasons.is_empty(), "无强制项时不应产生理由：{reasons:?}");
    }

    #[test]
    fn blocking_diagnostics_deny_with_counted_reason() {
        let diagnostics = vec![
            blocking_diagnostic("terminal state has outgoing transition"),
            blocking_diagnostic("action requires an undeclared capability"),
            warning_diagnostic("display name differs from element id"),
        ];
        assert_eq!(
            diagnostics.iter().filter(|d| d.is_blocking()).count(),
            2,
            "前置条件：两条 error + 一条 warning"
        );

        let (decision, reasons) = CompilationGate::default().evaluate(Some(true), &diagnostics);
        assert_eq!(decision, GateDecision::Deny);
        assert_eq!(
            reasons,
            vec!["2 blocking diagnostic(s) present".to_string()],
            "阻断理由必须给出可核对的诊断条数"
        );
    }

    #[test]
    fn warning_diagnostics_alone_do_not_deny() {
        let diagnostics = vec![warning_diagnostic(
            "display name is not used for references",
        )];
        let (decision, reasons) = CompilationGate::default().evaluate(Some(true), &diagnostics);
        assert_eq!(decision, GateDecision::Allow, "warning 不阻断：{reasons:?}");
        assert!(reasons.is_empty());
    }

    #[test]
    fn validation_diagnostic_blocking_flag_tracks_severity() {
        // 门禁依赖 `is_blocking`：这里把「哪些级别算阻断」钉住，避免 severity 语义漂移
        // 后门禁静默放行。
        assert!(blocking_diagnostic("error").is_blocking());
        assert!(!warning_diagnostic("warning").is_blocking());
    }

    #[test]
    fn gate_decision_serializes_to_snake_case() {
        // CLI / REST 输出直接序列化 GateDecision，判定名是对外契约。
        assert_eq!(
            serde_json::to_string(&GateDecision::Allow).expect("serialize allow"),
            "\"allow\""
        );
        assert_eq!(
            serde_json::to_string(&GateDecision::Deny).expect("serialize deny"),
            "\"deny\""
        );
    }
}

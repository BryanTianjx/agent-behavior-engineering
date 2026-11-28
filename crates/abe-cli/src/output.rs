//! 人类可读与机器可读输出渲染。

use abe_diagnostics::Diagnostic;
use serde::Serialize;

/// 诊断的 JSON 视图（与 `abe-diagnostics` 的序列化结构一致）。
#[derive(Debug, Serialize)]
pub struct DiagnosticJson {
    /// 诊断代码。
    pub code: String,
    /// 严重级别。
    pub severity: String,
    /// 诊断类别。
    pub category: String,
    /// 消息。
    pub message: String,
    /// 元素引用。
    pub element_refs: Vec<String>,
}

/// 渲染诊断为 JSON。
pub fn render_json(diagnostics: &[Diagnostic]) -> String {
    let view: Vec<DiagnosticJson> = diagnostics
        .iter()
        .map(|d| DiagnosticJson {
            code: d.code.to_string(),
            severity: d.severity.as_str().to_string(),
            category: d.category.as_str().to_string(),
            message: d.message.clone(),
            element_refs: d.element_refs.clone(),
        })
        .collect();
    serde_json::to_string_pretty(&view).unwrap_or_else(|_| "[]".to_string())
}

/// 渲染诊断为文本。
pub fn render_diagnostics(diagnostics: &[Diagnostic]) -> String {
    if diagnostics.is_empty() {
        return "no diagnostics".to_string();
    }
    let mut out = String::new();
    for d in diagnostics {
        out.push_str(&format!(
            "[{}] {}: {}\n",
            d.severity.as_str(),
            d.code,
            d.message
        ));
        if !d.element_refs.is_empty() {
            out.push_str(&format!("    elements: {}\n", d.element_refs.join(", ")));
        }
        if let Some(hint) = &d.remediation_hint {
            out.push_str(&format!("    hint: {hint}\n"));
        }
    }
    out
}

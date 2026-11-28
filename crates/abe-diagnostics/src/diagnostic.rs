//! 诊断结构与构造器。

use serde::{Deserialize, Serialize};

use abe_core::Severity;

use crate::code::{DiagnosticCategory, DiagnosticCode};
use crate::span::{RelatedLocation, SourceLocation};

/// 结构化诊断（ABE-ENG-001 §10）。
///
/// 所有验证与转换命令均应能输出机器可读的 JSON 诊断；错误状态不得通过
/// 空报告或默认成功掩盖。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// 诊断代码，例如 `ABE-SEM-002`。
    pub code: DiagnosticCode,
    /// 严重级别。
    pub severity: Severity,
    /// 诊断类别。
    pub category: DiagnosticCategory,
    /// 人类可读消息。
    pub message: String,
    /// 主定位。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_location: Option<SourceLocation>,
    /// 关联定位。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_locations: Vec<RelatedLocation>,
    /// 关联的 IR 元素引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub element_refs: Vec<String>,
    /// 关联的需求引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_refs: Vec<String>,
    /// 修复提示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation_hint: Option<String>,
    /// 来源产物引用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_artifact_ref: Option<String>,
}

impl Diagnostic {
    /// 以错误级别创建诊断。
    pub fn error(code: DiagnosticCode, message: impl Into<String>) -> DiagnosticBuilder {
        DiagnosticBuilder::new(code, Severity::Error, message)
    }

    /// 以警告级别创建诊断。
    pub fn warning(code: DiagnosticCode, message: impl Into<String>) -> DiagnosticBuilder {
        DiagnosticBuilder::new(code, Severity::Warning, message)
    }

    /// 是否阻断门禁。
    pub fn is_blocking(&self) -> bool {
        self.severity.is_blocking()
    }
}

/// 诊断构造器。
pub struct DiagnosticBuilder {
    code: DiagnosticCode,
    severity: Severity,
    message: String,
    primary_location: Option<SourceLocation>,
    related_locations: Vec<RelatedLocation>,
    element_refs: Vec<String>,
    requirement_refs: Vec<String>,
    remediation_hint: Option<String>,
    source_artifact_ref: Option<String>,
}

impl DiagnosticBuilder {
    /// 创建构造器。
    pub fn new(code: DiagnosticCode, severity: Severity, message: impl Into<String>) -> Self {
        Self {
            code,
            severity,
            message: message.into(),
            primary_location: None,
            related_locations: Vec::new(),
            element_refs: Vec::new(),
            requirement_refs: Vec::new(),
            remediation_hint: None,
            source_artifact_ref: None,
        }
    }

    /// 设置主定位。
    pub fn primary_location(mut self, location: SourceLocation) -> Self {
        self.primary_location = Some(location);
        self
    }

    /// 追加关联定位。
    pub fn related_location(mut self, related: RelatedLocation) -> Self {
        self.related_locations.push(related);
        self
    }

    /// 追加 IR 元素引用。
    pub fn element_ref(mut self, element_ref: impl Into<String>) -> Self {
        self.element_refs.push(element_ref.into());
        self
    }

    /// 追加需求引用。
    pub fn requirement_ref(mut self, requirement_ref: impl Into<String>) -> Self {
        self.requirement_refs.push(requirement_ref.into());
        self
    }

    /// 设置修复提示。
    pub fn remediation(mut self, hint: impl Into<String>) -> Self {
        self.remediation_hint = Some(hint.into());
        self
    }

    /// 设置来源产物引用。
    pub fn source_artifact(mut self, artifact: impl Into<String>) -> Self {
        self.source_artifact_ref = Some(artifact.into());
        self
    }

    /// 构造完成。
    pub fn build(self) -> Diagnostic {
        Diagnostic {
            code: self.code,
            severity: self.severity,
            category: self.code.category(),
            message: self.message,
            primary_location: self.primary_location,
            related_locations: self.related_locations,
            element_refs: self.element_refs,
            requirement_refs: self.requirement_refs,
            remediation_hint: self.remediation_hint,
            source_artifact_ref: self.source_artifact_ref,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_populates_all_fields() {
        let diag = Diagnostic::error(
            DiagnosticCode::new(DiagnosticCategory::CrossModel, 4),
            "MSC response is not enabled by the current SDL state",
        )
        .primary_location(SourceLocation::new("generated/msc/tool-flow.msc", 42, 5))
        .element_ref("state:WAITING_TOOL")
        .element_ref("message:TOOL_RESULT")
        .remediation("Add a legal transition or correct the MSC interaction")
        .build();

        assert_eq!(diag.code.to_string(), "ABE-CROSS-004");
        assert_eq!(diag.category, DiagnosticCategory::CrossModel);
        assert!(diag.is_blocking());
        assert_eq!(diag.element_refs.len(), 2);
    }

    #[test]
    fn serializes_to_machine_readable_json() {
        let diag = Diagnostic::error(
            DiagnosticCode::new(DiagnosticCategory::Schema, 1),
            "missing required field",
        )
        .build();
        let json = serde_json::to_string(&diag).expect("serialize diagnostic");
        assert!(json.contains("\"code\":\"ABE-SCHEMA-001\""));
        assert!(json.contains("\"severity\":\"error\""));
        assert!(json.contains("\"category\":\"schema\""));
    }
}

//! 请求 / 响应 DTO。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// 创建 / 导入项目请求。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateProjectRequest {
    /// 项目标识。
    pub project_id: String,
    /// 项目名称。
    pub name: String,
    /// Canonical IR 内容（可选：导入既有 IR）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_ir: Option<serde_json::Value>,
}

/// 验证任务响应。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationJobResponse {
    /// 任务标识。
    pub job_id: String,
    /// 是否通过。
    pub passed: bool,
    /// 诊断（JSON 可序列化）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<DiagnosticDto>,
}

/// 诊断 DTO（不依赖 `abe-diagnostics` 的内部结构以保持 API 解耦）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticDto {
    /// 诊断代码。
    pub code: String,
    /// 严重级别。
    pub severity: String,
    /// 类别。
    pub category: String,
    /// 消息。
    pub message: String,
    /// 元素引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub element_refs: Vec<String>,
}

/// 任务查询响应。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobResponse {
    /// 任务标识。
    pub job_id: String,
    /// 任务状态：`queued` / `running` / `succeeded` / `failed`。
    pub status: String,
    /// 结果产物引用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_ref: Option<String>,
    /// 诊断。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<DiagnosticDto>,
}

/// 由诊断构造 DTO。
pub fn diagnostic_to_dto(d: &abe_diagnostics::Diagnostic) -> DiagnosticDto {
    DiagnosticDto {
        code: d.code.to_string(),
        severity: d.severity.as_str().to_string(),
        category: d.category.as_str().to_string(),
        message: d.message.clone(),
        element_refs: d.element_refs.clone(),
    }
}

/// 把项目标识字符串转换为稳定标识。
pub fn parse_project_id(raw: &str) -> Result<StableId, String> {
    StableId::new(format!("project:{raw}")).map_err(|e| e.to_string())
}

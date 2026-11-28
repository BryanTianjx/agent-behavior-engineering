//! Backend 插件接口契约（ABE-ENG-001 §8.1、§8.2）。

use serde::{Deserialize, Serialize};

use abe_core::FeatureSet;
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;

use crate::artifact::{ModelArtifact, ModelDocument};

/// Backend 能力项：每项能力**独立**声明。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendCapability {
    /// 支持从 IR 生成模型。
    Generate,
    /// 支持解析模型。
    Parse,
    /// 支持往返（generate → parse → 等价）。
    RoundTrip,
}

/// Backend 描述符。
///
/// 必须声明 backend_id、backend_version、supported_language_version、
/// 支持 / 不支持的 IR 特性、映射类型、各项能力、外部工具版本与资源限制、
/// 诊断定位能力、确定性等级和已知语义损失。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendDescriptor {
    /// Backend 标识。
    pub backend_id: String,
    /// Backend 版本。
    pub backend_version: String,
    /// 支持的语言 / 格式版本。
    pub supported_language_version: String,
    /// 支持的 IR 特性。
    pub supported_ir_features: FeatureSet,
    /// 明确不支持的 IR 特性。
    pub unsupported_features: FeatureSet,
    /// 映射类型（lossless / refinement / projection / approximation）。
    pub mapping_types: Vec<String>,
    /// 独立声明的能力。
    pub capabilities: Vec<BackendCapability>,
    /// 外部工具名称（无外部工具则为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool: Option<String>,
    /// 外部工具版本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool_version: Option<String>,
    /// 执行模式。
    pub execution_mode: String,
    /// 资源限制描述。
    pub resource_limits: String,
    /// 是否具备诊断定位能力。
    pub supports_diagnostic_locations: bool,
    /// 确定性等级。
    pub determinism: String,
    /// 已知语义损失。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_semantic_losses: Vec<String>,
}

impl BackendDescriptor {
    /// 是否支持某项能力。
    pub fn supports(&self, capability: BackendCapability) -> bool {
        self.capabilities.contains(&capability)
    }
}

/// 能力检查报告。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityReport {
    /// 是否完全支持。
    pub supported: bool,
    /// 缺失的 IR 特性。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_features: Vec<String>,
    /// 诊断信息。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// 生成选项。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendOptions {
    /// 目标文件名（不含扩展名）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
    /// 额外选项。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<(String, String)>,
}

/// 解析选项。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseOptions {
    /// 解析所用的 Backend 版本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend_version: Option<String>,
}

/// 生成产物。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedArtifact {
    /// 产物。
    pub artifact: ModelArtifact,
    /// 转换诊断。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// 模型验证报告。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    /// 是否通过。
    pub passed: bool,
    /// 诊断。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// Backend 插件接口。
///
/// 外部工具一律通过 Adapter 接入，锁定版本，提供 capability declaration、
/// timeout、resource limit、diagnostics normalization 与 reproducibility metadata。
pub trait ModelBackend: Send + Sync {
    /// 返回描述符。
    fn descriptor(&self) -> BackendDescriptor;

    /// 检查该 Backend 是否支持给定 IR。
    fn check_capabilities(&self, ir: &CanonicalIrPackage) -> CapabilityReport;

    /// 从 IR 生成模型。
    fn generate(
        &self,
        ir: &CanonicalIrPackage,
        options: &BackendOptions,
    ) -> Result<GeneratedArtifact, Vec<Diagnostic>>;

    /// 解析模型为内部 AST。
    fn parse(
        &self,
        input: &ModelArtifact,
        options: &ParseOptions,
    ) -> Result<ModelDocument, Vec<Diagnostic>>;

    /// 校验模型。
    fn validate(&self, model: &ModelDocument) -> Result<ValidationReport, Vec<Diagnostic>>;
}

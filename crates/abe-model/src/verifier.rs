//! Verifier 插件接口契约（ABE-ENG-001 §8.3）。

use serde::{Deserialize, Serialize};

use abe_core::{Digest, FeatureSet};
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;

/// 形式化性质。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Property {
    /// 性质标识。
    pub property_id: String,
    /// 性质名称。
    pub name: String,
    /// 性质表达（受控文本）。
    pub expression: String,
    /// 性质类别。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub property_type: Option<String>,
}

/// 验证资源限制。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationLimits {
    /// 超时秒数。
    pub timeout_seconds: u64,
    /// 内存上限（MB）。
    pub memory_limit_mb: Option<u64>,
    /// 状态空间上限。
    pub max_states: Option<u64>,
}

impl Default for VerificationLimits {
    fn default() -> Self {
        Self {
            timeout_seconds: 60,
            memory_limit_mb: Some(2048),
            max_states: None,
        }
    }
}

/// 验证结论。
///
/// `Unknown` / `Timeout` **不得**映射为通过（ABE-ENG-001 §8.3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VerificationOutcome {
    /// 已证明通过。
    Verified,
    /// 发现反例。
    CounterexampleFound,
    /// 结论未知。
    Unknown,
    /// 超时。
    Timeout,
    /// 工具错误。
    ToolError,
    /// 不支持。
    Unsupported,
}

impl VerificationOutcome {
    /// 是否为“通过”。**只有** `Verified` 才是通过。
    pub fn is_verified(&self) -> bool {
        matches!(self, VerificationOutcome::Verified)
    }
}

/// 形式化产物（投影后的模型 + 工具输入摘要）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormalArtifact {
    /// 产物标识。
    pub artifact_id: String,
    /// 产生该投影的 Verifier。
    pub verifier_id: String,
    /// 工具输入内容。
    pub content: String,
    /// 工具输入摘要。
    pub input_digest: Digest,
    /// 使用的性质。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
}

/// 验证报告。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationReport {
    /// 性质标识。
    pub property_id: String,
    /// 结论。
    pub outcome: VerificationOutcome,
    /// 反例轨迹（如有）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counterexample: Option<String>,
    /// 假设声明：验证结论必须绑定假设和模型边界（ABE-ENG-001 §1.3）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// 模型边界说明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_boundary: Option<String>,
    /// 使用的工具版本。
    pub tool_version: String,
    /// 诊断。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

impl VerificationReport {
    /// 是否判定为通过。
    pub fn is_verified(&self) -> bool {
        self.outcome.is_verified()
    }
}

/// Verifier 描述符。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifierDescriptor {
    /// Verifier 标识。
    pub verifier_id: String,
    /// Verifier 版本。
    pub verifier_version: String,
    /// 支持的性质类型。
    pub supported_property_types: FeatureSet,
    /// 外部工具名称。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool: Option<String>,
    /// 外部工具版本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_tool_version: Option<String>,
    /// 资源限制。
    pub resource_limits: VerificationLimits,
    /// 隔离方式。
    pub isolation: String,
}

/// Verifier 插件接口。
pub trait FormalVerifier: Send + Sync {
    /// 返回描述符。
    fn descriptor(&self) -> VerifierDescriptor;

    /// 把 IR 与性质投影为形式化产物。
    fn project(
        &self,
        ir: &CanonicalIrPackage,
        properties: &[Property],
    ) -> Result<FormalArtifact, Vec<Diagnostic>>;

    /// 执行验证。
    fn verify(
        &self,
        artifact: &FormalArtifact,
        limits: &VerificationLimits,
    ) -> Result<Vec<VerificationReport>, Vec<Diagnostic>>;
}

//! 项目 manifest（对应 ABE-ENG-001 附录 A）。

use serde::{Deserialize, Serialize};

use abe_core::{StableId, Version};

/// 行为画像声明。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorProfileRef {
    /// 画像标识。
    pub id: String,
    /// 画像版本。
    pub version: String,
}

/// 产物路径声明。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactPaths {
    /// Canonical IR 路径。
    pub canonical_ir: String,
    /// 需求文件路径。
    pub requirements: String,
    /// 生成的 MSC 目录。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msc: Option<String>,
    /// 生成的 SDL 目录。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdl: Option<String>,
    /// 生成的 BPMN 目录。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpmn: Option<String>,
}

/// 工具链版本声明。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolchainVersions {
    /// ABE 版本。
    pub abe_version: String,
    /// 各 Backend 的锁定版本。
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub backends: std::collections::BTreeMap<String, String>,
}

/// 必需的保证检查项。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequiredCheck {
    /// Schema 校验。
    Schema,
    /// 语义校验。
    Semantic,
    /// 跨模型校验。
    CrossModel,
    /// 形式化验证。
    Formal,
    /// Runtime 符合性。
    RuntimeConformance,
}

/// 保证策略。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssurancePolicy {
    /// 必需检查项。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_checks: Vec<RequiredCheck>,
}

/// 项目 manifest。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectManifest {
    /// 项目标识。
    pub id: StableId,
    /// 项目名称。
    pub name: String,
    /// 项目版本。
    pub project_version: Version,
    /// IR Schema 版本。
    pub ir_schema_version: Version,
    /// 行为画像。
    pub behavior_profile: BehaviorProfileRef,
    /// 产物路径。
    pub artifacts: ArtifactPaths,
    /// 工具链版本。
    pub toolchain: ToolchainVersions,
    /// 保证策略。
    pub assurance: AssurancePolicy,
}

impl ProjectManifest {
    /// 序列化为 YAML。
    pub fn to_yaml(&self) -> Result<String, serde_yaml_ng::Error> {
        serde_yaml_ng::to_string(self)
    }

    /// 从 YAML 解析。
    pub fn from_yaml(raw: &str) -> Result<Self, serde_yaml_ng::Error> {
        serde_yaml_ng::from_str(raw)
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> ProjectManifest {
        ProjectManifest {
            id: StableId::new("project:demo").expect("valid id"),
            name: "Demo Project".to_string(),
            project_version: Version::new(0, 1, 0),
            ir_schema_version: Version::new(0, 1, 0),
            behavior_profile: BehaviorProfileRef {
                id: "BP-01".to_string(),
                version: "0.1.0".to_string(),
            },
            artifacts: ArtifactPaths {
                canonical_ir: "models/canonical-ir.json".to_string(),
                requirements: "requirements/requirements.yaml".to_string(),
                msc: Some("generated/msc/".to_string()),
                sdl: None,
                bpmn: None,
            },
            toolchain: ToolchainVersions {
                abe_version: "0.1.0".to_string(),
                backends: std::collections::BTreeMap::from([(
                    "msc".to_string(),
                    "locked-version".to_string(),
                )]),
            },
            assurance: AssurancePolicy {
                required_checks: vec![RequiredCheck::Schema, RequiredCheck::CrossModel],
            },
        }
    }

    #[test]
    fn manifest_yaml_round_trip_preserves_every_field() {
        let manifest = manifest();
        let yaml = manifest.to_yaml().expect("serialize manifest to yaml");
        let parsed = ProjectManifest::from_yaml(&yaml).expect("parse manifest from yaml");
        assert_eq!(
            parsed, manifest,
            "manifest 的 YAML 往返必须无损（产物溯源依赖它）"
        );
        assert!(
            yaml.contains("required_checks:") && yaml.contains("- cross_model"),
            "必需检查项必须以机器可读名写入 YAML：\n{yaml}"
        );
    }

    #[test]
    fn manifest_rejects_yaml_missing_a_required_field() {
        let yaml = manifest().to_yaml().expect("serialize manifest");
        let broken = yaml
            .lines()
            .filter(|line| !line.starts_with("ir_schema_version:"))
            .collect::<Vec<_>>()
            .join("\n");

        let error = ProjectManifest::from_yaml(&broken)
            .expect_err("缺少 ir_schema_version 的 manifest 必须解析失败");
        assert!(
            error.to_string().contains("ir_schema_version"),
            "解析错误必须指出缺失字段：{error}"
        );
    }

    #[test]
    fn required_checks_serialize_to_snake_case() {
        let expected = [
            (RequiredCheck::Schema, "schema"),
            (RequiredCheck::Semantic, "semantic"),
            (RequiredCheck::CrossModel, "cross_model"),
            (RequiredCheck::Formal, "formal"),
            (RequiredCheck::RuntimeConformance, "runtime_conformance"),
        ];
        for (check, name) in expected {
            assert_eq!(
                serde_json::to_string(&check).expect("serialize required check"),
                format!("\"{name}\""),
                "必需检查项的名称是对外契约（abe.project.yaml 里按名字声明）"
            );
        }
    }

    #[test]
    fn unset_backend_artifact_paths_are_omitted() {
        let yaml = manifest().to_yaml().expect("serialize manifest");
        assert!(
            yaml.contains("msc: generated/msc/"),
            "已声明的后端路径必须写出：\n{yaml}"
        );
        assert!(
            !yaml.contains("sdl:") && !yaml.contains("bpmn:"),
            "未声明的后端路径不得写成显式 null：\n{yaml}"
        );
    }
}

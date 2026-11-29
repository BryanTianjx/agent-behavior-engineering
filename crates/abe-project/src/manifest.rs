//! Project manifest (corresponding to ABE-ENG-001 Appendix A).

use serde::{Deserialize, Serialize};

use abe_core::{StableId, Version};

/// Behavior profile declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorProfileRef {
    /// Profile identifier.
    pub id: String,
    /// Profile version.
    pub version: String,
}

/// Artifact path declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactPaths {
    /// Canonical IR path.
    pub canonical_ir: String,
    /// Requirements file path.
    pub requirements: String,
    /// Generated MSC directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msc: Option<String>,
    /// Generated SDL directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdl: Option<String>,
    /// Generated BPMN directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpmn: Option<String>,
}

/// Toolchain version declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolchainVersions {
    /// ABE version.
    pub abe_version: String,
    /// Pinned versions of each Backend.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub backends: std::collections::BTreeMap<String, String>,
}

/// Required assurance checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequiredCheck {
    /// Schema validation.
    Schema,
    /// Semantic validation.
    Semantic,
    /// Cross-model validation.
    CrossModel,
    /// Formal verification.
    Formal,
    /// Runtime conformance.
    RuntimeConformance,
}

/// Assurance policy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssurancePolicy {
    /// Required checks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_checks: Vec<RequiredCheck>,
}

/// Project manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectManifest {
    /// Project identifier.
    pub id: StableId,
    /// Project name.
    pub name: String,
    /// Project version.
    pub project_version: Version,
    /// IR Schema version.
    pub ir_schema_version: Version,
    /// Behavior profile.
    pub behavior_profile: BehaviorProfileRef,
    /// Artifact paths.
    pub artifacts: ArtifactPaths,
    /// Toolchain versions.
    pub toolchain: ToolchainVersions,
    /// Assurance policy.
    pub assurance: AssurancePolicy,
}

impl ProjectManifest {
    /// Serialize to YAML.
    pub fn to_yaml(&self) -> Result<String, serde_yaml_ng::Error> {
        serde_yaml_ng::to_string(self)
    }

    /// Parse from YAML.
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
            "YAML round-trip of the manifest must be lossless (artifact provenance depends on it)"
        );
        assert!(
            yaml.contains("required_checks:") && yaml.contains("- cross_model"),
            "Required checks must be written to YAML with machine-readable names:\n{yaml}"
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
            .expect_err("A manifest missing ir_schema_version must fail to parse");
        assert!(
            error.to_string().contains("ir_schema_version"),
            "The parse error must name the missing field: {error}"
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
                "The names of required checks are an external contract (declared by name in abe.project.yaml)"
            );
        }
    }

    #[test]
    fn unset_backend_artifact_paths_are_omitted() {
        let yaml = manifest().to_yaml().expect("serialize manifest");
        assert!(
            yaml.contains("msc: generated/msc/"),
            "Declared backend paths must be written out:\n{yaml}"
        );
        assert!(
            !yaml.contains("sdl:") && !yaml.contains("bpmn:"),
            "Undeclared backend paths must not be written as explicit null:\n{yaml}"
        );
    }
}

//! 映射清单。

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId};

/// 转换映射类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MappingType {
    /// 在声明的语义子集中保持语义等价。
    Lossless,
    /// 将抽象行为细化为更具体行为。
    Refinement,
    /// 从 IR 投影出特定分析视图（省略部分语义维度）。
    Projection,
    /// 近似映射，可能存在语义损失。
    Approximation,
}

impl MappingType {
    /// 是否可能存在语义损失。
    pub fn may_lose_semantics(&self) -> bool {
        matches!(self, MappingType::Projection | MappingType::Approximation)
    }
}

/// 语义损失记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticLoss {
    /// 损失描述。
    pub description: String,
    /// 受影响的元素引用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_elements: Vec<String>,
    /// 风险说明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<String>,
}

/// 单条转换记录。
///
/// 结构对应 ABE-ARCH-001 §8 `TransformationRecord`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingRecord {
    /// 转换标识。
    pub transformation_id: StableId,
    /// 源模型标识。
    pub source_model_id: String,
    /// 源模型版本。
    pub source_version: String,
    /// 目标模型标识。
    pub target_model_id: String,
    /// 目标模型版本。
    pub target_version: String,
    /// 规则集版本。
    pub rule_set_version: String,
    /// 映射类型。
    pub mapping_type: MappingType,
    /// 假设。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// 语义损失。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub semantic_loss: Vec<SemanticLoss>,
    /// 验证状态。
    pub verification_status: String,
    /// 工具链版本。
    pub toolchain_version: String,
}

/// 映射清单。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingManifest {
    /// 清单标识。
    pub manifest_id: StableId,
    /// 来源 IR 摘要。
    pub source_ir_digest: Digest,
    /// 转换记录。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<MappingRecord>,
}

impl MappingManifest {
    /// 构造清单。
    pub fn new(manifest_id: StableId, source_ir_digest: Digest) -> Self {
        Self {
            manifest_id,
            source_ir_digest,
            records: Vec::new(),
        }
    }

    /// 追加一条转换记录。
    pub fn push(&mut self, record: MappingRecord) {
        self.records.push(record);
    }

    /// 清单是否声明了任何语义损失。
    pub fn has_semantic_loss(&self) -> bool {
        self.records
            .iter()
            .any(|r| r.mapping_type.may_lose_semantics() || !r.semantic_loss.is_empty())
    }

    /// 全部假设（去重后按序）。
    pub fn all_assumptions(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for record in &self.records {
            for assumption in &record.assumptions {
                if !out.contains(&assumption.as_str()) {
                    out.push(assumption.as_str());
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(
        id: &str,
        mapping_type: MappingType,
        assumptions: &[&str],
        semantic_loss: Vec<SemanticLoss>,
    ) -> MappingRecord {
        MappingRecord {
            transformation_id: StableId::new(id).expect("valid transform id"),
            source_model_id: "pkg-demo".to_string(),
            source_version: "1.0.0".to_string(),
            target_model_id: "model-demo".to_string(),
            target_version: "1.0.0".to_string(),
            rule_set_version: "0.1.0".to_string(),
            mapping_type,
            assumptions: assumptions.iter().map(|a| a.to_string()).collect(),
            semantic_loss,
            verification_status: "compiled".to_string(),
            toolchain_version: "abe-transform/test".to_string(),
        }
    }

    fn loss(description: &str) -> SemanticLoss {
        SemanticLoss {
            description: description.to_string(),
            affected_elements: vec!["transition:T1".to_string()],
            risk: Some("runtime must re-check the guard".to_string()),
        }
    }

    #[test]
    fn only_projection_and_approximation_may_lose_semantics() {
        assert!(!MappingType::Lossless.may_lose_semantics());
        assert!(!MappingType::Refinement.may_lose_semantics());
        assert!(
            MappingType::Projection.may_lose_semantics(),
            "投影会省略语义维度，必须被标记为可能损失"
        );
        assert!(MappingType::Approximation.may_lose_semantics());
    }

    #[test]
    fn manifest_declares_loss_from_mapping_type_or_explicit_entries() {
        let digest = Digest::of_str("ir");
        let mut manifest = MappingManifest::new(StableId::new("manifest:m").expect("id"), digest);
        assert!(!manifest.has_semantic_loss(), "空清单不得声称有语义损失");

        // 分支一：映射类型本身就是损失类。
        manifest.push(record(
            "transform:a",
            MappingType::Projection,
            &[],
            Vec::new(),
        ));
        assert!(
            manifest.has_semantic_loss(),
            "Projection 映射即使没有显式条目也必须算作语义损失"
        );

        // 分支二：类型无损，但显式记录了损失。
        let mut explicit = MappingManifest::new(
            StableId::new("manifest:b").expect("id"),
            Digest::of_str("ir"),
        );
        explicit.push(record(
            "transform:b",
            MappingType::Lossless,
            &[],
            vec![loss("guard expressions are not evaluated")],
        ));
        assert!(
            explicit.has_semantic_loss(),
            "显式语义损失条目不得因类型无损而被忽略"
        );

        // 反向：无损类型 + 无条目 = 无损失。
        let mut clean = MappingManifest::new(
            StableId::new("manifest:c").expect("id"),
            Digest::of_str("ir"),
        );
        clean.push(record(
            "transform:c",
            MappingType::Refinement,
            &[],
            Vec::new(),
        ));
        assert!(!clean.has_semantic_loss());
    }

    #[test]
    fn all_assumptions_dedupes_and_keeps_first_seen_order() {
        let mut manifest = MappingManifest::new(
            StableId::new("manifest:a").expect("id"),
            Digest::of_str("ir"),
        );
        manifest.push(record(
            "transform:a",
            MappingType::Projection,
            &[
                "runtime enforces the contract",
                "tokens are issued by the runtime",
            ],
            Vec::new(),
        ));
        manifest.push(record(
            "transform:b",
            MappingType::Projection,
            &["tokens are issued by the runtime", "guards are opaque"],
            Vec::new(),
        ));

        assert_eq!(
            manifest.all_assumptions(),
            vec![
                "runtime enforces the contract",
                "tokens are issued by the runtime",
                "guards are opaque",
            ],
            "假设必须去重且保留首次出现顺序（清单输出需可复现）"
        );
    }

    #[test]
    fn manifest_serializes_digest_and_snake_case_mapping_types() {
        let mut manifest = MappingManifest::new(
            StableId::new("manifest:a").expect("id"),
            Digest::of_str("canonical-ir"),
        );
        manifest.push(record(
            "transform:a",
            MappingType::Lossless,
            &[],
            Vec::new(),
        ));
        let json = serde_json::to_value(&manifest).expect("serialize manifest");

        assert_eq!(json["manifest_id"], "manifest:a");
        assert_eq!(
            json["source_ir_digest"],
            Digest::of_str("canonical-ir").as_str(),
            "摘要必须序列化为裸十六进制字符串"
        );
        assert_eq!(json["records"][0]["mapping_type"], "lossless");
        let parsed: MappingManifest = serde_json::from_value(json).expect("deserialize manifest");
        assert_eq!(parsed, manifest);
    }
}

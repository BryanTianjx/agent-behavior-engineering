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

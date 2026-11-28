//! 模型产物抽象。

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId};

/// 产物种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelArtifactKind {
    /// MSC 时序图。
    Msc,
    /// SDL 状态机。
    Sdl,
    /// BPMN 2.0 流程。
    Bpmn,
    /// Petri 网。
    PetriNet,
    /// TLA+ 规格。
    Tla,
    /// Alloy 模型。
    Alloy,
    /// Mermaid 派生视图（**非权威**：仅为轻量级可视化表达）。
    Mermaid,
}

impl ModelArtifactKind {
    /// 文件扩展名。
    pub fn extension(&self) -> &'static str {
        match self {
            ModelArtifactKind::Msc => "msc",
            ModelArtifactKind::Sdl => "sdl",
            ModelArtifactKind::Bpmn => "bpmn",
            ModelArtifactKind::PetriNet => "pnml",
            ModelArtifactKind::Tla => "tla",
            ModelArtifactKind::Alloy => "als",
            ModelArtifactKind::Mermaid => "mmd",
        }
    }

    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            ModelArtifactKind::Msc => "msc",
            ModelArtifactKind::Sdl => "sdl",
            ModelArtifactKind::Bpmn => "bpmn",
            ModelArtifactKind::PetriNet => "petri_net",
            ModelArtifactKind::Tla => "tla",
            ModelArtifactKind::Alloy => "alloy",
            ModelArtifactKind::Mermaid => "mermaid",
        }
    }
}

/// 模型产物：某个 Backend 生成的文件化产物。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelArtifact {
    /// 产物标识。
    pub artifact_id: StableId,
    /// 产物种类。
    pub kind: ModelArtifactKind,
    /// 生成该产物的 Backend 标识。
    pub backend_id: String,
    /// Backend 版本。
    pub backend_version: String,
    /// 产物内容。
    pub content: String,
    /// 内容摘要。
    pub digest: Digest,
    /// 来源 IR 摘要。
    pub source_ir_digest: Digest,
    /// 转换规则集版本。
    pub rule_set_version: String,
}

impl ModelArtifact {
    /// 构造产物并计算摘要。
    pub fn new(
        artifact_id: StableId,
        kind: ModelArtifactKind,
        backend_id: impl Into<String>,
        backend_version: impl Into<String>,
        content: impl Into<String>,
        source_ir_digest: Digest,
        rule_set_version: impl Into<String>,
    ) -> Self {
        let content = content.into();
        let digest = Digest::of_str(&content);
        Self {
            artifact_id,
            kind,
            backend_id: backend_id.into(),
            backend_version: backend_version.into(),
            content,
            digest,
            source_ir_digest,
            rule_set_version: rule_set_version.into(),
        }
    }
}

/// 模型文档：Backend 解析产物后得到的统一内部表示。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelDocument {
    /// 解析所用的 Backend 标识。
    pub backend_id: String,
    /// Backend 版本。
    pub backend_version: String,
    /// 内部 AST。
    pub ast: crate::ast::ModelAst,
}

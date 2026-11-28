//! 统一图形节点标识与节点级追溯（ABE-VIS-001 §6.1）。
//!
//! 设计要点：
//! - **稳定标识**：节点 id 由 Canonical IR 元素引用（`kind:id`）生成，或由 crate 名
//!   生成，**不**依赖 Mermaid 行号、渲染顺序或图形坐标。同一个 IR 元素在不同视图里
//!   得到同一个 `node_id`，这是「统一节点标识」的可验证含义。
//! - **节点级追溯**：每个来自 IR 的节点携带 `ir_element_ref`，可用
//!   [`CanonicalIrPackage::contains_element`] 在 IR 中解析（IR 是判据，视图是被告）。
//! - **派生视图**：产物恒带 `is_derived_view = true` 与非空 `known_semantic_losses`，
//!   IR 派生视图还带 `source_ir_digest`，架构视图带 `source_facts_digest`。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use abe_core::{Digest, StableId};
use abe_ir::{CanonicalIrPackage, ElementRef};

use crate::artifact::{ModelArtifact, ModelArtifactKind};

/// 视图转换规则集版本（写入 [`ModelArtifact::rule_set_version`]）。
///
/// 这是**转换规则**的版本，不是渲染后端版本；后端版本由 `backend_version` 承载。
/// R1.0 的转换规则与 Canonical IR 0.1 对齐。
pub const DIAGRAM_RULE_SET_VERSION: &str = "0.1.0";

/// 图形节点类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagramNodeType {
    /// 参与者。
    Actor,
    /// 行为状态。
    State,
    /// 状态转换。
    Transition,
    /// 行为动作。
    Action,
    /// 工作流容器。
    Workflow,
    /// 交互场景。
    Interaction,
    /// 消息。
    Message,
    /// crate（架构 / 依赖视图）。
    Crate,
}

impl DiagramNodeType {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            DiagramNodeType::Actor => "actor",
            DiagramNodeType::State => "state",
            DiagramNodeType::Transition => "transition",
            DiagramNodeType::Action => "action",
            DiagramNodeType::Workflow => "workflow",
            DiagramNodeType::Interaction => "interaction",
            DiagramNodeType::Message => "message",
            DiagramNodeType::Crate => "crate",
        }
    }
}

/// 图形关系类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagramEdgeRelation {
    /// 状态转换。
    Transition,
    /// 消息传递。
    Message,
    /// 声明顺序上的先后（动作序列）。
    Precedes,
    /// 包含关系（工作流 → 动作）。
    Contains,
    /// crate 依赖（架构 / 依赖视图）。
    DependsOn,
}

impl DiagramEdgeRelation {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            DiagramEdgeRelation::Transition => "transition",
            DiagramEdgeRelation::Message => "message",
            DiagramEdgeRelation::Precedes => "precedes",
            DiagramEdgeRelation::Contains => "contains",
            DiagramEdgeRelation::DependsOn => "depends_on",
        }
    }
}

/// 图形节点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramNode {
    /// 稳定节点标识（跨视图、跨次渲染不变）。
    pub node_id: String,
    /// 节点类型。
    pub node_type: DiagramNodeType,
    /// 人可读标签（可重复，不承担定位职责）。
    pub label: String,
    /// Canonical IR 元素引用。
    ///
    /// IR 派生视图恒为 `Some`；架构 / 依赖视图的节点不来自 IR，故为 `None`
    /// （其定位信息在 `attributes["crate"]`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<ElementRef>,
    /// 附加属性（例如 `state_kind`、`layer`、`crate`），键排序保证确定性。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
}

impl DiagramNode {
    /// 构造节点（IR 派生）。
    pub fn for_ir_element(
        node_type: DiagramNodeType,
        element: ElementRef,
        label: impl Into<String>,
    ) -> Self {
        Self {
            node_id: element.to_string(),
            node_type,
            label: label.into(),
            ir_element_ref: Some(element),
            attributes: BTreeMap::new(),
        }
    }

    /// 构造节点（非 IR 来源，例如 crate）。
    pub fn for_external(
        node_id: impl Into<String>,
        node_type: DiagramNodeType,
        label: impl Into<String>,
    ) -> Self {
        Self {
            node_id: node_id.into(),
            node_type,
            label: label.into(),
            ir_element_ref: None,
            attributes: BTreeMap::new(),
        }
    }

    /// 追加属性。
    pub fn with_attribute(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.attributes.insert(key.into(), value.into());
        self
    }

    /// 读取属性。
    pub fn attribute(&self, key: &str) -> Option<&str> {
        self.attributes.get(key).map(|s| s.as_str())
    }
}

/// 图形关系（边）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramEdge {
    /// 稳定边标识。
    pub edge_id: String,
    /// 源节点 id。
    pub source: String,
    /// 目标节点 id。
    pub target: String,
    /// 关系类型。
    pub relation: DiagramEdgeRelation,
    /// 人可读标签。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// 该边对应的 IR 元素引用（例如状态转换、消息）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_element_ref: Option<ElementRef>,
}

impl DiagramEdge {
    /// 构造边。
    pub fn new(
        source: impl Into<String>,
        target: impl Into<String>,
        relation: DiagramEdgeRelation,
    ) -> Self {
        Self {
            edge_id: String::new(),
            source: source.into(),
            target: target.into(),
            relation,
            label: None,
            ir_element_ref: None,
        }
    }

    /// 设置标签。
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// 设置 IR 元素引用。
    pub fn with_ir_element_ref(mut self, element: ElementRef) -> Self {
        self.ir_element_ref = Some(element);
        self
    }
}

/// 双向定位索引：`node_id ⇄ ir_element_ref`。
///
/// 正向：节点 → IR 元素（判断「视图是否指向真实存在的 IR 元素」）。
/// 反向：IR 元素 → 节点（判断「IR 元素是否被视图覆盖」，以及同一元素在各视图中的节点）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramTraceIndex {
    node_to_element: BTreeMap<String, String>,
    element_to_nodes: BTreeMap<String, Vec<String>>,
}

impl DiagramTraceIndex {
    /// 由节点列表建立索引。
    pub fn build(nodes: &[DiagramNode]) -> Self {
        let mut node_to_element = BTreeMap::new();
        let mut element_to_nodes: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for node in nodes {
            if let Some(element) = &node.ir_element_ref {
                let key = element.as_str().to_string();
                node_to_element.insert(node.node_id.clone(), key.clone());
                element_to_nodes
                    .entry(key)
                    .or_default()
                    .push(node.node_id.clone());
            }
        }
        for ids in element_to_nodes.values_mut() {
            ids.sort();
            ids.dedup();
        }
        Self {
            node_to_element,
            element_to_nodes,
        }
    }

    /// 正向定位：节点 → IR 元素引用。
    pub fn element_of(&self, node_id: &str) -> Option<&str> {
        self.node_to_element.get(node_id).map(|s| s.as_str())
    }

    /// 反向定位：IR 元素引用 → 节点 id 列表。
    pub fn nodes_of(&self, element_ref: &str) -> &[String] {
        self.element_to_nodes
            .get(element_ref)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// 已建立索引的节点数（不含无 IR 引用的节点）。
    pub fn node_count(&self) -> usize {
        self.node_to_element.len()
    }

    /// 被覆盖的 IR 元素数量。
    pub fn element_count(&self) -> usize {
        self.element_to_nodes.len()
    }
}

/// 可视化产物：派生视图 + 统一节点模型 + 节点级追溯。
///
/// 与 [`ModelArtifact`] 的关系：`ModelArtifact` 是「文件化产物」（内容 + 摘要），
/// 本类型在它之上补齐图形节点 / 关系与派生视图声明。IR 派生视图可无损转换为
/// `ModelArtifact`（[`DiagramArtifact::to_model_artifact`]）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramArtifact {
    /// 图形工件标识。
    pub diagram_id: StableId,
    /// 视图种类。
    pub view: super::ViewKind,
    /// 渲染后端标识。
    pub backend_id: String,
    /// 渲染后端版本。
    pub backend_version: String,
    /// 图形节点。
    pub nodes: Vec<DiagramNode>,
    /// 图形关系。
    pub edges: Vec<DiagramEdge>,
    /// 渲染出的视图文面（Mermaid 文本）。
    pub content: String,
    /// 视图文面摘要。
    pub content_digest: Digest,
    /// 来源 Canonical IR 摘要（IR 派生视图必有；架构 / 依赖视图为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ir_digest: Option<Digest>,
    /// 来源架构事实摘要（架构 / 依赖视图必有；IR 派生视图为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_facts_digest: Option<Digest>,
    /// 是否为派生视图（恒为 `true`：可视化不是事实来源）。
    pub is_derived_view: bool,
    /// 无法表达的语义（**必须**非空）。
    pub known_semantic_losses: Vec<String>,
}

impl DiagramArtifact {
    /// 按 `node_id` 查找节点。
    pub fn node(&self, node_id: &str) -> Option<&DiagramNode> {
        self.nodes.iter().find(|n| n.node_id == node_id)
    }

    /// 按视图种类查找节点列表。
    pub fn nodes_of_type(&self, node_type: DiagramNodeType) -> Vec<&DiagramNode> {
        self.nodes
            .iter()
            .filter(|n| n.node_type == node_type)
            .collect()
    }

    /// 建立双向定位索引。
    pub fn trace_index(&self) -> DiagramTraceIndex {
        DiagramTraceIndex::build(&self.nodes)
    }

    /// 正向校验：返回所有在 IR 中无法解析的 `ir_element_ref`。
    ///
    /// 空表示「视图里的每个节点都能在 Canonical IR 中定位」。
    pub fn unresolved_element_refs(&self, ir: &CanonicalIrPackage) -> Vec<String> {
        let mut out: Vec<String> = self
            .nodes
            .iter()
            .filter_map(|n| n.ir_element_ref.as_ref())
            .filter(|element| !ir.contains_element(element))
            .map(|element| element.as_str().to_string())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// 节点未携带 IR 引用的 `node_id` 列表（架构 / 依赖视图以外的视图应为空）。
    pub fn nodes_without_ir_ref(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .nodes
            .iter()
            .filter(|n| n.ir_element_ref.is_none())
            .map(|n| n.node_id.clone())
            .collect();
        out.sort();
        out
    }

    /// 转换为文件化产物。IR 派生视图才有意义；架构视图返回 `None`（无来源 IR 摘要）。
    pub fn to_model_artifact(&self, kind: ModelArtifactKind) -> Option<ModelArtifact> {
        let source_ir_digest = self.source_ir_digest.clone()?;
        Some(ModelArtifact::new(
            StableId::new(self.diagram_id.as_str()).ok()?,
            kind,
            self.backend_id.clone(),
            self.backend_version.clone(),
            self.content.clone(),
            source_ir_digest,
            DIAGRAM_RULE_SET_VERSION,
        ))
    }

    /// 机器可读索引（供 `abe visualize --json` 与外部工具使用）。
    pub fn to_index_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

impl std::fmt::Display for DiagramEdgeRelation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

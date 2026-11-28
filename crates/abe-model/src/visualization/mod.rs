//! 可视化层契约（第三层）。
//!
//! 依据 ABE-ENG-001 §3 与 §8.2 的分层原则：**建模方法的原生格式是权威产物，
//! 可视化产物恒为派生视图（`Projection`）**。
//!
//! 关键约束：
//! - 可视化输出**不得**取代原生格式成为事实来源；
//! - 可视化后端**必须**声明它无法表达的语义（`known_semantic_losses`），
//!   不得因可视化工具的表达力不足而静默丢弃语义（ABE-ENG-001 §17 风险
//!   「模型转换伪无损 / 错误保证」）；
//! - 可视化产物**不得**进入 Runtime Contract / Evidence / Conformance 链路
//!   （ABE-ENG-001 §7.2、§7.3）。

#![forbid(unsafe_code)]

pub mod mermaid;

pub use mermaid::MermaidBackend;

use serde::{Deserialize, Serialize};

use abe_core::FeatureSet;
use abe_diagnostics::Diagnostic;
use abe_ir::CanonicalIrPackage;

use crate::artifact::ModelArtifact;

/// 可视化视图种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    /// 时序 / 交互视图。
    Sequence,
    /// 状态机视图。
    State,
    /// 流程视图。
    Flowchart,
}

impl ViewKind {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            ViewKind::Sequence => "sequence",
            ViewKind::State => "state",
            ViewKind::Flowchart => "flowchart",
        }
    }
}

/// 可视化后端描述符。
///
/// 字段与 §8.2 的 `BackendDescriptor` 对齐，额外强调可视化特有的
/// 「派生视图」与「语义损失」声明义务。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualizationDescriptor {
    /// 后端标识。
    pub visualization_id: String,
    /// 后端版本。
    pub visualization_version: String,
    /// 支持的视图种类。
    pub supported_views: Vec<ViewKind>,
    /// 支持的 IR 特性。
    pub supported_ir_features: FeatureSet,
    /// 无法表达的语义（**必须**显式声明）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_semantic_losses: Vec<String>,
    /// 输出文件扩展名。
    pub file_extension: String,
    /// 是否为派生视图（恒为 `true`：可视化不是事实来源）。
    pub is_derived_view: bool,
}

/// 可视化后端接口。
///
/// 与 `ModelBackend`（原生格式）并列，两者产出不同的产物：
/// `ModelBackend` 产出权威模型，`VisualizationBackend` 产出派生视图。
pub trait VisualizationBackend: Send + Sync {
    /// 返回描述符。
    fn descriptor(&self) -> VisualizationDescriptor;

    /// 渲染指定视图。
    fn render(
        &self,
        ir: &CanonicalIrPackage,
        view: ViewKind,
    ) -> Result<ModelArtifact, Vec<Diagnostic>>;
}

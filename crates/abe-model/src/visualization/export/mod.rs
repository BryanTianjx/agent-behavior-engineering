//! 导出层：把派生视图产物写成 SVG / PNG / PDF。
//!
//! 设计约束：
//! - **不引入外部工具**：ABE 的可视化导出不得依赖第三方 CLI 或图形库
//!   （ABE-ENG-001 §5、ABE-ADR-011），因此 SVG / PDF 由本模块直接写出，
//!   PNG 使用内置光栅器 + 内置 PNG 编码器；
//! - **确定性**：同一产物 → 同一字节流（无时间戳、无随机布局、无 HashMap 顺序）；
//! - **派生视图身份**：SVG 在根元素写入 `data-derived-view="true"` 与来源摘要，
//!   其余格式通过 [`ExportedFile::digest`] 与产物摘要对应；
//! - **诚实的降级**：PNG / PDF 只内置 ASCII 字形，非 ASCII 标签降级为 `?`，
//!   降级与未导出的自环边都会写入 [`ExportedFile::warnings`]，不静默丢弃。

mod font;
mod layout;
mod pdf;
mod png;
mod svg;

pub use layout::{layout, PlacedDiagram, PlacedEdge, PlacedNode};

use abe_core::Digest;
use abe_diagnostics::{Diagnostic, DiagnosticCategory, DiagnosticCode};
use serde::{Deserialize, Serialize};

use crate::visualization::diagram::DiagramArtifact;

/// 导出格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    /// 矢量 SVG（文本保真）。
    Svg,
    /// 位图 PNG（内置点阵字形）。
    Png,
    /// 矢量 PDF（内置 Helvetica 基础字体）。
    Pdf,
}

impl ExportFormat {
    /// 机器可读名称。
    pub fn as_str(&self) -> &'static str {
        match self {
            ExportFormat::Svg => "svg",
            ExportFormat::Png => "png",
            ExportFormat::Pdf => "pdf",
        }
    }

    /// 文件扩展名。
    pub fn extension(&self) -> &'static str {
        self.as_str()
    }

    /// MIME 类型。
    pub fn media_type(&self) -> &'static str {
        match self {
            ExportFormat::Svg => "image/svg+xml",
            ExportFormat::Png => "image/png",
            ExportFormat::Pdf => "application/pdf",
        }
    }

    /// 由名称解析。
    pub fn parse(raw: &str) -> Option<Self> {
        Self::all().into_iter().find(|f| f.as_str() == raw)
    }

    /// 全部格式。
    pub fn all() -> [ExportFormat; 3] {
        [ExportFormat::Svg, ExportFormat::Png, ExportFormat::Pdf]
    }

    /// 是否只能用 ASCII 字形渲染（PNG / PDF）。
    fn ascii_only(&self) -> bool {
        !matches!(self, ExportFormat::Svg)
    }
}

impl std::fmt::Display for ExportFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 导出的文件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportedFile {
    /// 格式。
    pub format: ExportFormat,
    /// 文件字节。
    pub bytes: Vec<u8>,
    /// 字节摘要。
    pub digest: Digest,
    /// 导出降级说明（非 ASCII 标签、未导出的自环边等）。
    pub warnings: Vec<String>,
}

impl ExportedFile {
    /// 建议文件名（`<stem>.<ext>`）。
    pub fn file_name(&self, stem: &str) -> String {
        format!("{stem}.{}", self.format.extension())
    }
}

/// 画布面积上限（像素）：避免一次导出吃掉整机内存。
const MAX_PIXELS: f32 = 16_000_000.0;

fn export_error(message: impl Into<String>, remediation: &str) -> Vec<Diagnostic> {
    vec![Diagnostic::error(
        DiagnosticCode::new(DiagnosticCategory::Mapping, 24),
        message.into(),
    )
    .remediation(remediation)
    .build()]
}

/// 把图形产物导出为指定格式。
pub fn export_diagram(
    diagram: &DiagramArtifact,
    format: ExportFormat,
) -> Result<ExportedFile, Vec<Diagnostic>> {
    if diagram.nodes.is_empty() {
        return Err(export_error(
            format!("cannot export `{}`: the diagram has no nodes", diagram.view),
            "render a view that produces nodes before exporting",
        ));
    }

    let placed = layout(diagram);
    if placed.width * placed.height > MAX_PIXELS {
        return Err(export_error(
            format!(
                "cannot export `{}`: canvas {}x{} exceeds the {} pixel limit",
                diagram.view,
                placed.width.round(),
                placed.height.round(),
                MAX_PIXELS as u64
            ),
            "split the diagram into smaller views before exporting",
        ));
    }

    let mut warnings = placed.warnings.clone();
    if format.ascii_only() {
        let degraded = placed.nodes.iter().any(|n| !n.node.label.is_ascii())
            || placed
                .edges
                .iter()
                .any(|e| e.label.as_deref().is_some_and(|l| !l.is_ascii()));
        if degraded {
            warnings.push(
                "non-ASCII labels are rendered as '?' in PNG/PDF; export SVG for full text fidelity"
                    .to_string(),
            );
        }
    }

    let bytes = match format {
        ExportFormat::Svg => svg::render(diagram, &placed).into_bytes(),
        ExportFormat::Png => png::render(&placed),
        ExportFormat::Pdf => pdf::render(&placed),
    };

    Ok(ExportedFile {
        format,
        digest: Digest::of_bytes(&bytes),
        bytes,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_round_trip_through_names() {
        for format in ExportFormat::all() {
            assert_eq!(ExportFormat::parse(format.as_str()), Some(format));
            assert_eq!(format.extension(), format.as_str());
            assert!(!format.media_type().is_empty());
        }
        assert_eq!(ExportFormat::parse("jpeg"), None);
    }
}

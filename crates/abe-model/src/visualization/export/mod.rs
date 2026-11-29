//! Export layer: write derived-view artifacts to SVG / PNG / PDF.
//!
//! Design constraints:
//! - **no external tools**: ABE's visualization export must not depend on third-party CLIs
//!   or graphics libraries (ABE-ENG-001 §5, ABE-ADR-011), so SVG / PDF are written directly
//!   by this module and PNG uses a built-in rasterizer + built-in PNG encoder;
//! - **determinism**: same artifact → same byte stream (no timestamps, no random layout, no
//!   HashMap ordering);
//! - **derived-view identity**: SVG writes `data-derived-view="true"` and the source digest
//!   on the root element; other formats map to the artifact digest via
//!   [`ExportedFile::digest`];
//! - **honest degradation**: PNG / PDF only have ASCII glyphs and degrade non-ASCII labels
//!   to `?`; degradation and unexported self-loop edges are both written to
//!   [`ExportedFile::warnings`], never silently dropped.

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

/// Export format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    /// Vector SVG (text fidelity).
    Svg,
    /// Bitmap PNG (built-in bitmap glyphs).
    Png,
    /// Vector PDF (built-in Helvetica base font).
    Pdf,
}

impl ExportFormat {
    /// Machine-readable name.
    pub fn as_str(&self) -> &'static str {
        match self {
            ExportFormat::Svg => "svg",
            ExportFormat::Png => "png",
            ExportFormat::Pdf => "pdf",
        }
    }

    /// File extension.
    pub fn extension(&self) -> &'static str {
        self.as_str()
    }

    /// MIME type.
    pub fn media_type(&self) -> &'static str {
        match self {
            ExportFormat::Svg => "image/svg+xml",
            ExportFormat::Png => "image/png",
            ExportFormat::Pdf => "application/pdf",
        }
    }

    /// Parse from a name.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::all().into_iter().find(|f| f.as_str() == raw)
    }

    /// All formats.
    pub fn all() -> [ExportFormat; 3] {
        [ExportFormat::Svg, ExportFormat::Png, ExportFormat::Pdf]
    }

    /// Whether only ASCII glyphs can be rendered (PNG / PDF).
    fn ascii_only(&self) -> bool {
        !matches!(self, ExportFormat::Svg)
    }
}

impl std::fmt::Display for ExportFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Exported file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportedFile {
    /// Format.
    pub format: ExportFormat,
    /// File bytes.
    pub bytes: Vec<u8>,
    /// Byte digest.
    pub digest: Digest,
    /// Export degradation notes (non-ASCII labels, unexported self-loop edges, etc.).
    pub warnings: Vec<String>,
}

impl ExportedFile {
    /// Suggested file name (`<stem>.<ext>`).
    pub fn file_name(&self, stem: &str) -> String {
        format!("{stem}.{}", self.format.extension())
    }
}

/// Canvas area limit (pixels): avoid a single export consuming all machine memory.
const MAX_PIXELS: f32 = 16_000_000.0;

fn export_error(message: impl Into<String>, remediation: &str) -> Vec<Diagnostic> {
    vec![Diagnostic::error(
        DiagnosticCode::new(DiagnosticCategory::Mapping, 24),
        message.into(),
    )
    .remediation(remediation)
    .build()]
}

/// Export a graph artifact to the given format.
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

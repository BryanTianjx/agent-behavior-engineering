//! PDF export: minimal vector PDF writer (no third-party dependencies, no external tools).
//!
//! Output uses only the PDF base font Helvetica (no font file embedding needed); the content
//! stream is generated in the order "draw boxes, then edges, then text". Text width uses a
//! monospace approximation for centering, and non-ASCII characters degrade to `?` (export
//! SVG for exact typesetting).
//!
//! The artifact carries no volatile fields such as `/CreationDate` or `/ID`: same diagram →
//! same byte stream.

use crate::visualization::export::layout::{ascii_degrade, PlacedDiagram};

const FONT_SIZE: f32 = 10.0;
const LABEL_FONT_SIZE: f32 = 8.0;

/// Escape a PDF string literal.
fn escape_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            other => out.push(other),
        }
    }
    out
}

fn color_ops() -> &'static str {
    "0.33 0.38 0.42 RG\n0.96 0.97 0.97 rg\n"
}

fn content_stream(placed: &PlacedDiagram<'_>) -> String {
    let height = placed.height;
    let mut out = String::new();
    out.push_str(color_ops());
    out.push_str("0.9 w\n");

    // background
    out.push_str(&format!(
        "1 1 1 rg\n0 0 {} {} re f\n",
        placed.width.round(),
        height.round()
    ));
    out.push_str(color_ops());

    // title
    out.push_str(&format!(
        "0.2 0.2 0.2 rg\nBT /F1 11 Tf 24 {} Td ({}) Tj ET\n",
        (height - 20.0).round(),
        escape_text(&placed.title)
    ));

    // node boxes
    for node in &placed.nodes {
        let x = node.x;
        let y = height - node.y - node.height;
        out.push_str(&format!(
            "{x:.2} {y:.2} {w:.2} {h:.2} re\n",
            w = node.width,
            h = node.height
        ));
    }
    out.push_str("0.96 0.97 0.97 rg\n");
    for node in &placed.nodes {
        let x = node.x;
        let y = height - node.y - node.height;
        out.push_str(&format!(
            "{x:.2} {y:.2} {w:.2} {h:.2} re f\n",
            w = node.width,
            h = node.height
        ));
    }
    out.push_str("0.33 0.38 0.42 RG\n");
    for node in &placed.nodes {
        let x = node.x;
        let y = height - node.y - node.height;
        out.push_str(&format!(
            "{x:.2} {y:.2} {w:.2} {h:.2} re S\n",
            w = node.width,
            h = node.height
        ));
    }

    // edges and arrows
    for edge in &placed.edges {
        let (y1, y2) = (height - edge.y1, height - edge.y2);
        out.push_str(&format!(
            "{:.2} {:.2} m {:.2} {:.2} l S\n",
            edge.x1, y1, edge.x2, y2
        ));
        let dx = edge.x2 - edge.x1;
        let dy = edge.y2 - edge.y1;
        let length = (dx * dx + dy * dy).sqrt();
        if length >= 1.0 {
            let (ux, uy) = (dx / length, dy / length);
            let size = 8.0;
            let (lx, ly) = (
                edge.x2 - ux * size - uy * size * 0.5,
                y2 + uy * size - ux * size * 0.5,
            );
            let (rx, ry) = (
                edge.x2 - ux * size + uy * size * 0.5,
                y2 + uy * size + ux * size * 0.5,
            );
            out.push_str(&format!(
                "0.33 0.38 0.42 rg\n{:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l f\n",
                edge.x2, y2, lx, ly, rx, ry
            ));
        }
    }

    // node labels (centered)
    out.push_str("0.12 0.14 0.16 rg\n");
    for node in &placed.nodes {
        let label = node.fitted_label();
        let (text, _degraded) = ascii_degrade(&label);
        let width = text.chars().count() as f32 * FONT_SIZE * 0.55;
        let x = node.x + (node.width - width) / 2.0;
        let y = height - node.y - node.height / 2.0 - FONT_SIZE / 3.0;
        out.push_str(&format!(
            "BT /F1 {FONT_SIZE} Tf {x:.2} {y:.2} Td ({}) Tj ET\n",
            escape_text(&text)
        ));
    }

    // edge labels
    out.push_str("0.29 0.33 0.38 rg\n");
    for edge in &placed.edges {
        let Some(label) = &edge.label else {
            continue;
        };
        if label.is_empty() {
            continue;
        }
        let (text, _degraded) = ascii_degrade(label);
        let width = text.chars().count() as f32 * LABEL_FONT_SIZE * 0.55;
        let x = (edge.x1 + edge.x2) / 2.0 - width / 2.0;
        let y = height - (edge.y1 + edge.y2) / 2.0 + 3.0;
        out.push_str(&format!(
            "BT /F1 {LABEL_FONT_SIZE} Tf {x:.2} {y:.2} Td ({}) Tj ET\n",
            escape_text(&text)
        ));
    }

    out
}

/// Render to a PDF byte stream.
pub fn render(placed: &PlacedDiagram<'_>) -> Vec<u8> {
    let content = content_stream(placed);
    let mut objects: Vec<String> = Vec::new();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    objects.push("<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string());
    objects.push(format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.0} {h:.0}] \
         /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
        w = placed.width,
        h = placed.height
    ));
    objects.push(format!(
        "<< /Length {} >>\nstream\n{}endstream",
        content.len(),
        content
    ));
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_string(),
    );

    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{}\nendobj\n", index + 1, body));
    }

    let xref_offset = out.len();
    out.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    out.push_str("0000000000 65535 f \n");
    for offset in &offsets {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        objects.len() + 1
    ));
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_pdf_strings() {
        assert_eq!(escape_text("a(b)c\\d"), "a\\(b\\)c\\\\d");
    }
}

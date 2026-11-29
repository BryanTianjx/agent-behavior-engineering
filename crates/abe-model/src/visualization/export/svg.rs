//! SVG export: vector output, text fidelity (UTF-8), and can carry the source digest.

use crate::visualization::diagram::DiagramArtifact;
use crate::visualization::export::layout::PlacedDiagram;

/// Escape XML text.
fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Render to SVG text.
///
/// The root element carries `data-*` attributes recording the derived-view identity and the
/// source digest, so downstream tools can verify "which IR / facts this diagram was rendered
/// from".
pub fn render(diagram: &DiagramArtifact, placed: &PlacedDiagram<'_>) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" \
         data-diagram-id=\"{id}\" data-view=\"{view}\" data-derived-view=\"true\"{ir}{facts}>\n",
        w = placed.width.round(),
        h = placed.height.round(),
        id = escape_xml(diagram.diagram_id.as_str()),
        view = escape_xml(diagram.view.as_str()),
        ir = match &diagram.source_ir_digest {
            Some(digest) => format!(" data-source-ir-digest=\"{}\"", escape_xml(digest.as_str())),
            None => String::new(),
        },
        facts = match &diagram.source_facts_digest {
            Some(digest) => format!(
                " data-source-facts-digest=\"{}\"",
                escape_xml(digest.as_str())
            ),
            None => String::new(),
        },
    ));
    out.push_str("  <desc>");
    out.push_str(&escape_xml(&format!(
        "{}: derived visualization, not an authoritative artifact",
        diagram.view.as_str()
    )));
    out.push_str("</desc>\n");
    out.push_str("  <defs>\n");
    out.push_str(
        "    <marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" \
         markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\">\n",
    );
    out.push_str("      <path d=\"M 0 0 L 10 5 L 0 10 z\" fill=\"#55606b\"/>\n");
    out.push_str("    </marker>\n");
    out.push_str("  </defs>\n");
    out.push_str(&format!(
        "  <rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"#ffffff\"/>\n",
        placed.width.round(),
        placed.height.round()
    ));
    out.push_str(&format!(
        "  <text x=\"{x}\" y=\"{y}\" font-family=\"monospace\" font-size=\"12\" fill=\"#333333\">{title}</text>\n",
        x = 24,
        y = 30,
        title = escape_xml(&placed.title)
    ));

    out.push_str("  <g stroke=\"#55606b\" stroke-width=\"1.2\" fill=\"#f4f6f8\">\n");
    for placed_node in &placed.nodes {
        out.push_str(&format!(
            "    <rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"4\" data-node-id=\"{id}\" data-node-type=\"{kind}\"{ir}/>\n",
            x = placed_node.x.round(),
            y = placed_node.y.round(),
            w = placed_node.width.round(),
            h = placed_node.height.round(),
            id = escape_xml(&placed_node.node.node_id),
            kind = escape_xml(placed_node.node.node_type.as_str()),
            ir = match &placed_node.node.ir_element_ref {
                Some(reference) => format!(
                    " data-ir-element-ref=\"{}\"",
                    escape_xml(reference.as_str())
                ),
                None => String::new(),
            },
        ));
    }
    out.push_str("  </g>\n");

    out.push_str(
        "  <g stroke=\"#55606b\" stroke-width=\"1.2\" fill=\"none\" marker-end=\"url(#arrow)\">\n",
    );
    for placed_edge in &placed.edges {
        out.push_str(&format!(
            "    <line x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\" data-edge-id=\"{id}\"/>\n",
            x1 = placed_edge.x1.round(),
            y1 = placed_edge.y1.round(),
            x2 = placed_edge.x2.round(),
            y2 = placed_edge.y2.round(),
            id = escape_xml(&placed_edge.edge.edge_id),
        ));
    }
    out.push_str("  </g>\n");

    out.push_str("  <g font-family=\"monospace\" font-size=\"10\" fill=\"#1f2328\" text-anchor=\"middle\">\n");
    for placed_node in &placed.nodes {
        let (cx, cy) = placed_node.center();
        out.push_str(&format!(
            "    <text x=\"{x}\" y=\"{y}\">{label}</text>\n",
            x = cx.round(),
            y = (cy + 3.0).round(),
            label = escape_xml(&placed_node.fitted_label())
        ));
    }
    out.push_str("  </g>\n");

    out.push_str(
        "  <g font-family=\"monospace\" font-size=\"9\" fill=\"#4b5563\" text-anchor=\"middle\">\n",
    );
    for placed_edge in &placed.edges {
        if let Some(label) = &placed_edge.label {
            if label.is_empty() {
                continue;
            }
            out.push_str(&format!(
                "    <text x=\"{x}\" y=\"{y}\">{label}</text>\n",
                x = ((placed_edge.x1 + placed_edge.x2) / 2.0).round(),
                y = ((placed_edge.y1 + placed_edge.y2) / 2.0 - 3.0).round(),
                label = escape_xml(label)
            ));
        }
    }
    out.push_str("  </g>\n");
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_xml_markup() {
        assert_eq!(escape_xml("a<b&c\"d"), "a&lt;b&amp;c&quot;d");
    }
}

//! Export acceptance: SVG / PNG / PDF must be **truly parseable** artifacts, byte-deterministic.
//!
//! This does not compare "whether the diagram looks good"; it only verifies the hard facts
//! that can be re-run:
//! - file header, structure, dimensions, and byte digest for all three formats;
//! - the PNG zlib stream decodes back to the original scanlines via stored blocks (no
//!   third-party decompression library);
//! - the PDF xref offsets really point at the corresponding objects;
//! - exporting the same diagram twice yields identical bytes (determinism);
//! - SVG carries the derived-view identity and the source digest (traceability check).

use std::path::{Path, PathBuf};

use abe_core::architecture::ArchitectureFacts;
use abe_ir::CanonicalIrPackage;
use abe_model::{export_diagram, ExportFormat, MermaidBackend, ViewKind};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .to_path_buf()
}

fn example_ir() -> CanonicalIrPackage {
    let path = repo_root()
        .join("examples")
        .join("tool-agent")
        .join("canonical-ir.json");
    let raw = std::fs::read_to_string(&path).expect("example IR readable");
    CanonicalIrPackage::from_json(&raw).expect("example IR parses")
}

fn facts() -> ArchitectureFacts {
    ArchitectureFacts::from_repo_root(&repo_root()).expect("architecture facts are readable")
}

fn state_diagram() -> abe_model::DiagramArtifact {
    MermaidBackend::new()
        .render_diagram(&example_ir(), ViewKind::State)
        .expect("state view renders")
}

/// Inflate stored deflate blocks, returning the original bytes (used by tests to verify IDAT content self-consistency).
fn inflate_stored(zlib: &[u8]) -> Vec<u8> {
    assert_eq!(&zlib[..2], &[0x78, 0x01], "zlib header must be 0x78 0x01");
    let mut index = 2;
    let mut out = Vec::new();
    loop {
        let header = zlib[index];
        index += 1;
        assert_eq!(header & 0b110, 0, "only stored blocks are allowed");
        let len = u16::from_le_bytes([zlib[index], zlib[index + 1]]) as usize;
        let nlen = u16::from_le_bytes([zlib[index + 2], zlib[index + 3]]);
        assert_eq!(!(len as u16), nlen, "LEN/NLEN must be complementary");
        index += 4;
        out.extend_from_slice(&zlib[index..index + len]);
        index += len;
        if header & 1 == 1 {
            break;
        }
    }
    let expected_adler = u32::from_be_bytes([
        zlib[index],
        zlib[index + 1],
        zlib[index + 2],
        zlib[index + 3],
    ]);
    assert_eq!(
        index + 4,
        zlib.len(),
        "the zlib stream tail must be Adler-32 only"
    );
    // recompute Adler-32
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &out {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    assert_eq!(
        (b << 16) | a,
        expected_adler,
        "the Adler-32 checksum must be self-consistent"
    );
    out
}

/// Extract a chunk's data by PNG chunk structure.
fn png_chunks(png: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut chunks = Vec::new();
    let mut index = 8;
    while index + 8 <= png.len() {
        let len = u32::from_be_bytes([png[index], png[index + 1], png[index + 2], png[index + 3]])
            as usize;
        let kind = String::from_utf8_lossy(&png[index + 4..index + 8]).to_string();
        let data = png[index + 8..index + 8 + len].to_vec();
        chunks.push((kind, data));
        index += 12 + len;
    }
    chunks
}

#[test]
fn every_format_produces_a_parseable_file_for_every_view() {
    let ir = example_ir();
    let backend = MermaidBackend::new();
    let facts = facts();

    let mut diagrams: Vec<abe_model::DiagramArtifact> = Vec::new();
    for view in ViewKind::all() {
        let diagram = if view.is_ir_derived() {
            backend.render_diagram(&ir, view).expect("IR view renders")
        } else {
            backend
                .render_architecture_diagram(&facts, view)
                .expect("facts view renders")
        };
        diagrams.push(diagram);
    }

    for diagram in &diagrams {
        for format in ExportFormat::all() {
            let exported = export_diagram(diagram, format)
                .unwrap_or_else(|d| panic!("{} {format} exports: {d:?}", diagram.view));
            assert!(
                !exported.bytes.is_empty(),
                "{format} artifact must not be empty"
            );
            match format {
                ExportFormat::Svg => {
                    let text = String::from_utf8(exported.bytes.clone()).expect("SVG is UTF-8");
                    assert!(text.starts_with("<?xml"));
                    assert!(text.trim_end().ends_with("</svg>"));
                }
                ExportFormat::Png => {
                    assert_eq!(
                        &exported.bytes[..8],
                        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
                    );
                }
                ExportFormat::Pdf => {
                    assert!(exported.bytes.starts_with(b"%PDF-1.7"));
                    assert!(exported.bytes.ends_with(b"%%EOF\n"));
                }
            }
            assert_eq!(exported.digest, abe_core::Digest::of_bytes(&exported.bytes));
        }
    }
}

#[test]
fn export_is_byte_identical_on_repeated_runs() {
    let diagram = state_diagram();
    for format in ExportFormat::all() {
        let first = export_diagram(&diagram, format).expect("first export");
        let second = export_diagram(&diagram, format).expect("second export");
        assert_eq!(
            first.bytes, second.bytes,
            "{format} export must be a deterministic byte stream"
        );
    }
}

#[test]
fn svg_carries_derived_view_identity_and_source_digest() {
    let diagram = state_diagram();
    let exported = export_diagram(&diagram, ExportFormat::Svg).expect("svg exports");
    let text = String::from_utf8(exported.bytes).expect("svg is utf8");

    assert!(text.contains("data-derived-view=\"true\""));
    assert!(text.contains(&format!(
        "data-source-ir-digest=\"{}\"",
        diagram
            .source_ir_digest
            .as_ref()
            .expect("IR digest")
            .as_str()
    )));
    // Every node can be located in the SVG by node_id
    for node in &diagram.nodes {
        assert!(
            text.contains(&format!("data-node-id=\"{}\"", node.node_id)),
            "SVG is missing node {}",
            node.node_id
        );
        assert!(text.contains(&format!(
            "data-ir-element-ref=\"{}\"",
            node.ir_element_ref
                .as_ref()
                .expect("node has ir ref")
                .as_str()
        )));
    }
}

#[test]
fn png_stream_decodes_back_to_scanlines_of_the_declared_size() {
    let diagram = state_diagram();
    let exported = export_diagram(&diagram, ExportFormat::Png).expect("png exports");
    let chunks = png_chunks(&exported.bytes);

    let kinds: Vec<&str> = chunks.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(&kinds[..3], &["IHDR", "IDAT", "IEND"]);

    let ihdr = &chunks[0].1;
    let width = u32::from_be_bytes([ihdr[0], ihdr[1], ihdr[2], ihdr[3]]) as usize;
    let height = u32::from_be_bytes([ihdr[4], ihdr[5], ihdr[6], ihdr[7]]) as usize;
    assert!(width > 0 && height > 0);
    assert_eq!(ihdr[8], 8, "bit depth");
    assert_eq!(ihdr[9], 2, "truecolor RGB");

    let raw = inflate_stored(&chunks[1].1);
    assert_eq!(
        raw.len(),
        height * (1 + width * 3),
        "the total scanline length must match"
    );
    for row in 0..height {
        assert_eq!(
            raw[row * (1 + width * 3)],
            0,
            "the scanline filter must be None"
        );
    }
}

#[test]
fn pdf_xref_offsets_point_at_their_objects() {
    let diagram = state_diagram();
    let exported = export_diagram(&diagram, ExportFormat::Pdf).expect("pdf exports");
    let text = String::from_utf8(exported.bytes).expect("pdf is ascii");

    let startxref = text
        .rsplit_once("startxref\n")
        .map(|(_, tail)| tail.trim().trim_end_matches("%%EOF").trim().to_string())
        .expect("startxref present");
    let xref_offset: usize = startxref.parse().expect("startxref is a number");
    assert!(text[xref_offset..].starts_with("xref\n"));

    // Verify each xref offset really points at `N 0 obj` (skipping the free object 0 entry)
    let xref_body = &text[xref_offset..];
    let mut object_numbers = Vec::new();
    for (index, line) in xref_body.lines().skip(3).take(5).enumerate() {
        let offset: usize = line[..10].parse().expect("offset is numeric");
        let object_number = index + 1;
        assert!(
            text[offset..].starts_with(&format!("{object_number} 0 obj")),
            "xref offset {offset} does not point at the object header of object {object_number}"
        );
        object_numbers.push(offset);
    }
    assert_eq!(object_numbers.len(), 5, "the xref should contain 5 objects");
    assert!(text.contains("/MediaBox"));
    assert!(text.contains("/BaseFont /Helvetica"));
    assert!(text.contains("/Size 6"));
}

#[test]
fn non_ascii_labels_are_reported_for_raster_formats_only() {
    let mut diagram = state_diagram();
    diagram.nodes[0].label = "café".to_string();

    let png = export_diagram(&diagram, ExportFormat::Png).expect("png exports");
    assert!(
        png.warnings.iter().any(|w| w.contains("non-ASCII")),
        "PNG must declare the non-ASCII degradation, not silently drop text"
    );
    let pdf = export_diagram(&diagram, ExportFormat::Pdf).expect("pdf exports");
    assert!(pdf.warnings.iter().any(|w| w.contains("non-ASCII")));

    let svg = export_diagram(&diagram, ExportFormat::Svg).expect("svg exports");
    assert!(
        !svg.warnings.iter().any(|w| w.contains("non-ASCII")),
        "SVG preserves text and must not report degradation"
    );
    assert!(String::from_utf8_lossy(&svg.bytes).contains("café"));
}

#[test]
fn empty_diagram_is_rejected_instead_of_exporting_a_blank_file() {
    let mut diagram = state_diagram();
    diagram.nodes.clear();
    diagram.edges.clear();
    for format in ExportFormat::all() {
        let error = export_diagram(&diagram, format).expect_err("empty diagram is rejected");
        assert!(error[0].message.contains("no nodes"));
    }
}

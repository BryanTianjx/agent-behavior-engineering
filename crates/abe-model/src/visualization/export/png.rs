//! PNG export: built-in rasterization + built-in PNG encoder (no third-party dependencies, no external tools).
//!
//! Why write the encoder ourselves: ABE's visualization export must be **deterministic** and
//! **independent of external render tools** (ABE-ENG-001 §5 crate boundary and the "must not
//! depend on third-party CLIs" constraint). PNG's lossless zlib stream can be expressed with
//! stored (uncompressed) deflate blocks, byte-deterministic, with no compression library.
//!
//! Text uses the built-in 5x7 bitmap glyphs ([`super::font`]); non-ASCII characters degrade
//! to `?`, and degradation is summarized into `warnings` by [`super::export_diagram`].

use crate::visualization::export::font;
use crate::visualization::export::layout::{ascii_degrade, PlacedDiagram};

type Rgb = [u8; 3];

const BACKGROUND: Rgb = [255, 255, 255];
const BOX_FILL: Rgb = [244, 246, 248];
const STROKE: Rgb = [85, 96, 107];
const TEXT: Rgb = [31, 35, 40];
const LABEL: Rgb = [75, 85, 99];

/// A simple RGB raster canvas.
struct Raster {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Raster {
    fn new(width: usize, height: usize) -> Self {
        let mut pixels = vec![0u8; width * height * 3];
        for chunk in pixels.chunks_exact_mut(3) {
            chunk.copy_from_slice(&BACKGROUND);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    fn set(&mut self, x: i32, y: i32, color: Rgb) {
        if x < 0 || y < 0 {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        if x >= self.width || y >= self.height {
            return;
        }
        let index = (y * self.width + x) * 3;
        self.pixels[index..index + 3].copy_from_slice(&color);
    }

    fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: Rgb) {
        for dy in 0..height {
            for dx in 0..width {
                self.set(x + dx, y + dy, color);
            }
        }
    }

    fn stroke_rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: Rgb) {
        for dx in 0..width {
            self.set(x + dx, y, color);
            self.set(x + dx, y + height - 1, color);
        }
        for dy in 0..height {
            self.set(x, y + dy, color);
            self.set(x + width - 1, y + dy, color);
        }
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, color: Rgb) {
        let (mut x1, mut y1) = (x1.round() as i32, y1.round() as i32);
        let (x2, y2) = (x2.round() as i32, y2.round() as i32);
        let dx = (x2 - x1).abs();
        let dy = -(y2 - y1).abs();
        let sx = if x1 < x2 { 1 } else { -1 };
        let sy = if y1 < y2 { 1 } else { -1 };
        let mut error = dx + dy;
        loop {
            self.set(x1, y1, color);
            if x1 == x2 && y1 == y2 {
                break;
            }
            let doubled = 2 * error;
            if doubled >= dy {
                error += dy;
                x1 += sx;
            }
            if doubled <= dx {
                error += dx;
                y1 += sy;
            }
        }
    }

    fn arrow_head(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, color: Rgb) {
        let dx = x2 - x1;
        let dy = y2 - y1;
        let length = (dx * dx + dy * dy).sqrt();
        if length < 1.0 {
            return;
        }
        let (ux, uy) = (dx / length, dy / length);
        let size = 9.0f32;
        let (left_x, left_y) = (
            x2 - ux * size - uy * size * 0.55,
            y2 - uy * size + ux * size * 0.55,
        );
        let (right_x, right_y) = (
            x2 - ux * size + uy * size * 0.55,
            y2 - uy * size - ux * size * 0.55,
        );
        self.line(x2, y2, left_x, left_y, color);
        self.line(x2, y2, right_x, right_y, color);
    }

    /// Write a run of text (top-left coordinates); returns whether non-ASCII degradation occurred.
    fn text(&mut self, x: i32, y: i32, raw: &str, scale: usize, color: Rgb) -> bool {
        let (text, degraded) = ascii_degrade(raw);
        let mut cursor = x;
        for c in text.chars() {
            let pattern = font::glyph(c).unwrap_or_else(|| font::glyph('?').expect("? glyph"));
            for (row, bits) in pattern.iter().enumerate() {
                for column in 0..font::GLYPH_WIDTH {
                    let mask = 1 << (font::GLYPH_WIDTH - 1 - column);
                    if bits & mask == 0 {
                        continue;
                    }
                    self.fill_rect(
                        cursor + (column * scale) as i32,
                        y + (row * scale) as i32,
                        scale as i32,
                        scale as i32,
                        color,
                    );
                }
            }
            cursor += (font::GLYPH_ADVANCE * scale) as i32;
        }
        degraded
    }
}

/// CRC-32 (PNG chunk checksum).
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            if crc & 1 == 1 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc ^ 0xFFFF_FFFF
}

/// Adler-32 (zlib stream checksum).
fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in data {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let mut crc_input = Vec::with_capacity(4 + payload.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(payload);
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// Wrap a zlib stream in stored (uncompressed) deflate blocks: byte-deterministic, no compression library.
fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65_535).peekable();
    if raw.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    }
    while let Some(chunk) = chunks.next() {
        let final_block = chunks.peek().is_none();
        out.push(u8::from(final_block));
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

fn encode_png(raster: &Raster) -> Vec<u8> {
    let mut raw = Vec::with_capacity(raster.height * (1 + raster.width * 3));
    for row in 0..raster.height {
        raw.push(0u8); // filter type: None
        let start = row * raster.width * 3;
        raw.extend_from_slice(&raster.pixels[start..start + raster.width * 3]);
    }

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(raster.width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(raster.height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // bit depth 8, truecolor RGB, no interlace

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    push_chunk(&mut out, b"IHDR", &ihdr);
    push_chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    push_chunk(&mut out, b"IEND", &[]);
    out
}

/// Render to a PNG byte stream.
pub fn render(placed: &PlacedDiagram<'_>) -> Vec<u8> {
    let width = placed.width.round().max(1.0) as usize;
    let height = placed.height.round().max(1.0) as usize;
    let mut raster = Raster::new(width, height);

    raster.text(24, 12, &placed.title, 2, TEXT);
    for placed_node in &placed.nodes {
        let x = placed_node.x.round() as i32;
        let y = placed_node.y.round() as i32;
        let (w, h) = (
            placed_node.width.round() as i32,
            placed_node.height.round() as i32,
        );
        raster.fill_rect(x, y, w, h, BOX_FILL);
        raster.stroke_rect(x, y, w, h, STROKE);
        let label = placed_node.fitted_label();
        let text_width = font::text_width(&label, 2) as i32;
        let text_x = x + (w - text_width) / 2;
        let text_y = y + (h - (font::GLYPH_HEIGHT * 2) as i32) / 2;
        raster.text(text_x, text_y, &label, 2, TEXT);
    }
    for placed_edge in &placed.edges {
        raster.line(
            placed_edge.x1,
            placed_edge.y1,
            placed_edge.x2,
            placed_edge.y2,
            STROKE,
        );
        raster.arrow_head(
            placed_edge.x1,
            placed_edge.y1,
            placed_edge.x2,
            placed_edge.y2,
            STROKE,
        );
        if let Some(label) = &placed_edge.label {
            if !label.is_empty() {
                let text_width = font::text_width(label, 1) as i32;
                let mid_x = ((placed_edge.x1 + placed_edge.x2) / 2.0).round() as i32;
                let mid_y = ((placed_edge.y1 + placed_edge.y2) / 2.0).round() as i32;
                raster.text(mid_x - text_width / 2, mid_y - 10, label, 1, LABEL);
            }
        }
    }
    encode_png(&raster)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_and_adler32_match_known_vectors() {
        // CRC-32 of "123456789" = 0xCBF43926, Adler-32 = 0x091E01DE
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"123456789"), 0x091E_01DE);
    }

    #[test]
    fn stored_zlib_roundtrips_through_chunk_layout() {
        let raw = b"hello png".to_vec();
        let stream = zlib_stored(&raw);
        assert_eq!(&stream[..2], &[0x78, 0x01]);
        assert_eq!(&stream[stream.len() - 4..], &adler32(&raw).to_be_bytes());
    }

    #[test]
    fn png_header_and_chunks_are_well_formed() {
        let mut raster = Raster::new(4, 3);
        raster.set(1, 1, [1, 2, 3]);
        let png = encode_png(&raster);
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..20], &4u32.to_be_bytes());
        assert_eq!(&png[20..24], &3u32.to_be_bytes());
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }
}

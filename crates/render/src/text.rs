//! Text on the render side: laid-out glyphs become textured quads, and the coverage atlas becomes the premultiplied
//! RGBA a tinted sprite pipeline draws. Kept apart from the pipeline until text is a draw item.

use anyhow::{Result, bail};
use bytemuck::{Pod, Zeroable};
use fixed::Fx;
use game::Color;
use game::text::TextLayout;

/// One glyph's quad: corners in target pixels (y down, like layout space), the matching atlas rectangle in
/// normalized texture coordinates, and the palette index that tints it.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct GlyphQuad {
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
    pub tint: u32,
}

fn fx(v: Fx) -> f32 {
    v.0 as f32 / 65536.0
}

/// Appends a quad for each placed glyph of `layout`: layout space is scaled by `scale` and moved to `origin`, and
/// the UVs cover the glyph's rectangle in an atlas of `atlas_size` pixels. Every glyph is taken to be in that one
/// atlas, so give it a layout from a single font, or only the glyphs of one slot of a chain.
pub fn glyph_quads(
    layout: &TextLayout,
    origin: [f32; 2],
    scale: f32,
    atlas_size: [u32; 2],
    tint: Color,
    out: &mut Vec<GlyphQuad>,
) {
    let atlas = [atlas_size[0].max(1) as f32, atlas_size[1].max(1) as f32];
    for g in &layout.glyphs {
        let min = [origin[0] + fx(g.x) * scale, origin[1] + fx(g.y) * scale];
        let size = [g.width as f32, g.height as f32];
        let corner = [g.atlas[0] as f32, g.atlas[1] as f32];
        out.push(GlyphQuad {
            min,
            max: [min[0] + size[0] * scale, min[1] + size[1] * scale],
            uv_min: [corner[0] / atlas[0], corner[1] / atlas[1]],
            uv_max: [
                (corner[0] + size[0]) / atlas[0],
                (corner[1] + size[1]) / atlas[1],
            ],
            tint: u32::from(crate::pipeline::palette_tint(tint)),
        });
    }
}

/// Coverage to premultiplied white RGBA: `c` becomes `(c, c, c, c)`, so multiplying by a tint colours it.
pub fn coverage_to_rgba(coverage: &[u8]) -> Vec<u8> {
    coverage.iter().flat_map(|&c| [c; 4]).collect()
}

/// Decodes a packed glyph atlas (an 8-bit grayscale PNG) into its size and premultiplied white RGBA.
pub fn decode_atlas(png_bytes: &[u8]) -> Result<([u32; 2], Vec<u8>)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png_bytes)).read_info()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;
    if info.color_type != png::ColorType::Grayscale || info.bit_depth != png::BitDepth::Eight {
        bail!(
            "a glyph atlas must be 8-bit grayscale, not {:?} {:?}",
            info.color_type,
            info.bit_depth
        );
    }
    buf.truncate(info.buffer_size());
    Ok(([info.width, info.height], coverage_to_rgba(&buf)))
}

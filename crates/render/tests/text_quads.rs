//! Glyph quads from a text layout, and the coverage atlas as premultiplied RGBA.

use fixed::Fx;
use game::Color;
use game::text::{Align, DEFAULT_FONT_ATLAS, FontSize, Glyph, TextLayout, default_font, layout};
use render::text::{GlyphQuad, coverage_to_rgba, decode_atlas, glyph_quads};

/// Two letters, 10 px advance, 8x10 bitmaps 1 px right of the pen and 10 px above the baseline; ascent 12.
fn two_letters() -> TextLayout {
    let glyph = |ch, x| Glyph {
        ch,
        advance: Fx::from_int(10),
        left: 1,
        top: 10,
        width: 8,
        height: 10,
        atlas: [x, 0],
    };
    let px = Fx::from_int;
    let font = FontSize::new(
        16,
        px(12),
        px(-4),
        px(20),
        'a',
        vec![glyph('a', 10), glyph('b', 20)],
    );
    layout(&font.unwrap(), "ab", None, Align::Left)
}

fn quads(l: &TextLayout, origin: [f32; 2], scale: f32) -> Vec<GlyphQuad> {
    let mut out = Vec::new();
    glyph_quads(l, origin, scale, [512, 256], Color::Yellow, &mut out);
    out
}

#[test]
fn one_quad_per_visible_glyph() {
    let font = default_font();
    let l = layout(font.size(16).unwrap(), "Hi there", None, Align::Left);
    assert_eq!(l.glyphs.len(), 7);
    let mut out = Vec::new();
    glyph_quads(&l, [0.0, 0.0], 1.0, font.atlas_size, Color::White, &mut out);
    assert_eq!(out.len(), 7);
    glyph_quads(&l, [0.0, 0.0], 1.0, font.atlas_size, Color::White, &mut out);
    assert_eq!(out.len(), 14, "quads are appended");
    assert_eq!(std::mem::size_of::<GlyphQuad>(), 36);
}

#[test]
fn quads_are_offset_and_scaled_from_the_origin() {
    let q = quads(&two_letters(), [100.0, 50.0], 2.0);
    assert_eq!(q[0].min, [102.0, 54.0]);
    assert_eq!(q[0].max, [118.0, 74.0]);
    assert_eq!(q[1].min, [122.0, 54.0]);
    let q = quads(&two_letters(), [0.5, 0.0], 1.0);
    assert_eq!((q[0].min, q[0].max), ([1.5, 2.0], [9.5, 12.0]));
}

#[test]
fn uvs_are_the_glyph_rect_in_the_atlas() {
    let q = quads(&two_letters(), [0.0, 0.0], 3.0);
    assert_eq!(q[0].uv_min, [10.0 / 512.0, 0.0]);
    assert_eq!(q[0].uv_max, [18.0 / 512.0, 10.0 / 256.0]);
    assert_eq!(q[1].uv_min, [20.0 / 512.0, 0.0]);
}

#[test]
fn tint_is_the_palette_index() {
    let q = quads(&two_letters(), [0.0, 0.0], 1.0);
    assert!(
        q.iter()
            .all(|q| q.tint == u32::from(Color::Yellow.palette_index().unwrap()))
    );
}

#[test]
fn coverage_becomes_premultiplied_white() {
    assert_eq!(
        coverage_to_rgba(&[0, 128, 255]),
        [0, 0, 0, 0, 128, 128, 128, 128, 255, 255, 255, 255]
    );
}

#[test]
fn the_default_atlas_decodes_to_its_declared_size() {
    let font = default_font();
    let (size, rgba) = decode_atlas(DEFAULT_FONT_ATLAS).unwrap();
    assert_eq!(size, font.atlas_size);
    assert_eq!(rgba.len(), (size[0] * size[1] * 4) as usize);
    assert!(
        rgba.chunks(4)
            .all(|p| p[0] == p[3] && p[1] == p[3] && p[2] == p[3])
    );
    // The 'A' glyph's rectangle has full coverage somewhere.
    let a = font.size(48).unwrap().glyph('A');
    let full = (a.atlas[1]..a.atlas[1] + a.height).any(|y| {
        (a.atlas[0]..a.atlas[0] + a.width).any(|x| rgba[((y * size[0] + x) * 4) as usize] == 255)
    });
    assert!(full);
}

#[test]
fn a_non_grayscale_png_is_rejected() {
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, 1, 1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&[1, 2, 3, 4]).unwrap();
    w.finish().unwrap();
    assert!(decode_atlas(&bytes).is_err());
    assert!(decode_atlas(b"not a png").is_err());
}

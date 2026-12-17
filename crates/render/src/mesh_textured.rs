//! `DrawItem::Mesh` as textured triangles (skeletal animation contract, rule 20): each index's point placed
//! relative to the camera, sampling its sprite frame's atlas rectangle at the point's uv, its colours multiplied by
//! the tint. A malformed mesh (`game::mesh_is_drawable`), a clear tint or a frame of another atlas draws nothing.

use crate::draw_list::fx_units;
use bytemuck::{Pod, Zeroable};
use fixed::Vec2Fx;
use game::{Atlas, DrawItem, mesh_is_drawable};

/// One triangle corner for the textured mesh pipeline.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct TexturedVertex {
    /// Position relative to the camera, in units.
    pub pos: [f32; 2],
    /// The sample point in atlas texels.
    pub uv: [f32; 2],
    /// The atlas array layer.
    pub page: u32,
    /// The tint, `Rgba::packed` (sRGB, straight alpha).
    pub color: u32,
}

/// Size in bytes of one [`TexturedVertex`].
pub const TEXTURED_VERTEX_BYTES: u64 = std::mem::size_of::<TexturedVertex>() as u64;

/// Appends the triangles of a mesh item placed at `rel` with `points` (its own, or moved by interpolation); `flip`
/// mirrors y for the screen space. `atlas` is the frame's atlas, which the first atlas item fixes.
pub fn push_textured(
    out: &mut Vec<TexturedVertex>,
    atlas: &mut Option<&'static Atlas>,
    rel: [f32; 2],
    flip: bool,
    item: &DrawItem,
    points: &[Vec2Fx],
) {
    let DrawItem::Mesh {
        sprite,
        frame,
        uvs,
        indices,
        tint,
        ..
    } = item
    else {
        return;
    };
    if tint.a == 0 || !mesh_is_drawable(points, uvs, indices) {
        return;
    }
    let atlas = *atlas.get_or_insert(sprite.atlas());
    let Some(r) = sprite
        .rect(*frame)
        .filter(|_| std::ptr::eq(atlas, sprite.atlas()))
    else {
        return;
    };
    let texel = |at: u16, size: u16, start: u16| {
        f32::from(start) + f32::from(size) * (f32::from(at) / 65535.0)
    };
    let whole = indices.len() / 3 * 3;
    for &i in &indices[..whole] {
        let (p, uv) = (points[usize::from(i)], uvs[usize::from(i)]);
        let y = fx_units(p.y);
        out.push(TexturedVertex {
            pos: [rel[0] + fx_units(p.x), rel[1] + if flip { -y } else { y }],
            uv: [texel(uv[0], r.w, r.x), texel(uv[1], r.h, r.y)],
            page: u32::from(r.page),
            color: tint.packed(),
        });
    }
}

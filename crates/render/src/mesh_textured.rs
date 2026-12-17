//! `DrawItem::Mesh` as textured triangles (skeletal animation contract, rule 20): each index's point placed
//! relative to the camera, sampling its sprite frame's atlas rectangle at the point's uv, its colours multiplied by
//! the tint. A malformed mesh (`game::mesh_is_drawable`), a clear tint or a frame of another atlas draws nothing.

use bytemuck::{Pod, Zeroable};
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

/// Appends the triangles of a mesh item placed at `rel` with `moved`, its points in units from its origin (its own,
/// or moved by interpolation, `draw_list::interpolated_mesh_points`); `flip` mirrors y for the screen space.
/// `atlas` is the frame's atlas, which the first atlas item fixes.
pub fn push_textured(
    out: &mut Vec<TexturedVertex>,
    atlas: &mut Option<&'static Atlas>,
    rel: [f32; 2],
    flip: bool,
    item: &DrawItem,
    moved: &[[f32; 2]],
) {
    let DrawItem::Mesh {
        points,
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
    if tint.a == 0 || !mesh_is_drawable(points, uvs, indices) || moved.len() != points.len() {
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
        let (p, uv) = (moved[usize::from(i)], uvs[usize::from(i)]);
        out.push(TexturedVertex {
            pos: [rel[0] + p[0], rel[1] + if flip { -p[1] } else { p[1] }],
            uv: [texel(uv[0], r.w, r.x), texel(uv[1], r.h, r.y)],
            page: u32::from(r.page),
            color: tint.packed(),
        });
    }
}

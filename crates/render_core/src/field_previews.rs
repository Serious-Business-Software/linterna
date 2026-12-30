//! What digs would change, as the corners a graphics card draws.

use crate::debug_lines3d::DebugLineVert3d;
use crate::frame3d::rel_lerp;
use fixed::WorldPos3;
use game::d3::DrawList3d;

/// The corners of all previews of a list as seen between the cameras `pe` and `ce`. They stand still between ticks, as the
/// ground does.
pub(crate) fn corners(list: &DrawList3d, [pe, ce]: [WorldPos3; 2], t: f32) -> Vec<DebugLineVert3d> {
    let mut out = Vec::new();
    for (preview, color) in list.field_previews() {
        let c = color.rgba();
        let corner = |(point, normal): (&fixed::Vec3Fx, &fixed::Vec3Fx)| {
            let at = WorldPos3::ORIGIN.offset(*point);
            // Darker below than above, so that a shape can be read without any light.
            let up = normal.y.0 as f32 / 65536.0;
            let shade = |v: u8| (f32::from(v) * (0.75 + 0.25 * up)) as u8;
            DebugLineVert3d {
                pos: rel_lerp(pe, at, ce, at, t),
                color: [shade(c.r), shade(c.g), shade(c.b), c.a],
            }
        };
        let points = preview.points.iter().zip(&preview.normals);
        let points: Vec<_> = points.map(corner).collect();
        let places = preview.triangles.iter().flatten();
        out.extend(places.map(|&p| points[p as usize]));
    }
    out
}

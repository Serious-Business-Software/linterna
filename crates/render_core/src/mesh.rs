//! `DrawItem::Polygon` and `DrawItem::Polyline` as plain coloured triangles (shapes and maps
//! contract, SA-19): a polygon's triangles as given, and each stroke ring as one quad per segment
//! plus a bevel triangle on the outer side of every join.

use crate::draw_list::fx_units;
use bytemuck::{Pod, Zeroable};
use fixed::Vec2Fx;
use game::{DrawItem, Rgba};

/// One triangle corner for the mesh pipeline.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub struct MeshVertex {
    /// Position relative to the camera, in units.
    pub pos: [f32; 2],
    /// The colour, `Rgba::packed` (sRGB, straight alpha).
    pub color: u32,
}

/// Size in bytes of one [`MeshVertex`].
pub const MESH_VERTEX_BYTES: u64 = std::mem::size_of::<MeshVertex>() as u64;

/// Appends the triangles of a polygon or stroke item placed at `rel`; `flip` mirrors y for the
/// screen space. Anything else, a clear colour, an index past the points or a width of zero
/// appends nothing.
pub fn push_mesh(out: &mut Vec<MeshVertex>, rel: [f32; 2], flip: bool, item: &DrawItem) {
    let at = |p: &Vec2Fx| {
        let y = fx_units(p.y);
        [rel[0] + fx_units(p.x), rel[1] + if flip { -y } else { y }]
    };
    let mut vertex = |pos: [f32; 2], color: Rgba| {
        out.push(MeshVertex {
            pos,
            color: color.packed(),
        })
    };
    match item {
        DrawItem::Polygon {
            points,
            indices,
            color,
            ..
        } => {
            let whole = indices.len() / 3 * 3;
            if color.a == 0 || indices[..whole].iter().any(|&i| i as usize >= points.len()) {
                return;
            }
            for &i in &indices[..whole] {
                vertex(at(&points[i as usize]), *color);
            }
        }
        DrawItem::Polyline {
            rings,
            width,
            color,
            ..
        } => {
            let half = fx_units(*width) / 2.0;
            if color.a == 0 || half <= 0.0 {
                return;
            }
            for ring in rings {
                let points: Vec<[f32; 2]> = ring.points.iter().map(at).collect();
                for [a, b, c] in stroke(&points, ring.closed, half) {
                    vertex(a, *color);
                    vertex(b, *color);
                    vertex(c, *color);
                }
            }
        }
        _ => {}
    }
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

/// The left normal of `a -> b` scaled to `half`, or `None` for a zero-length segment.
fn normal(a: [f32; 2], b: [f32; 2], half: f32) -> Option<[f32; 2]> {
    let d = sub(b, a);
    let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
    (len > 0.0).then(|| [-d[1] / len * half, d[0] / len * half])
}

/// A stroke segment's ends, left normal, length, and its quad's corners as
/// [start left, start right, end left, end right].
type Segment = ([f32; 2], [f32; 2], [f32; 2], f32, [[f32; 2]; 4]);

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn scale(a: [f32; 2], k: f32) -> [f32; 2] {
    [a[0] * k, a[1] * k]
}

/// The triangles of one stroke ring, none overlapping another, so a translucent stroke blends
/// once everywhere. Each segment is a quad whose sides are offset half the width. At a join both
/// quads end on the inner side at the point where their offset edges cross, and one triangle from
/// that point to the two outer corners fills the outside of the turn (a bevel). When the crossing
/// lies further along either segment than half its length (a turn too sharp for it), the quads end
/// at the join's centre point instead.
fn stroke(points: &[[f32; 2]], closed: bool, half: f32) -> Vec<[[f32; 2]; 3]> {
    let n = points.len();
    let count = if closed { n } else { n.saturating_sub(1) };
    let mut segments: Vec<Segment> = (0..count)
        .filter_map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            let d = sub(b, a);
            let m = normal(a, b, half)?;
            let corners = [add(a, m), sub(a, m), add(b, m), sub(b, m)];
            Some((a, b, m, dot(d, d).sqrt(), corners))
        })
        .collect();
    let k = segments.len();
    let joins = if closed { k } else { k.saturating_sub(1) };
    let mut fans = Vec::new();
    for i in 0..joins {
        let j = (i + 1) % k;
        let ((a, v, m1, l1, _), (_, c, m2, l2, _)) = (segments[i], segments[j]);
        let (d1, d2) = (sub(v, a), sub(c, v));
        let turn = d1[0] * d2[1] - d1[1] * d2[0];
        if turn == 0.0 {
            continue;
        }
        // The inner side is the left (+normal) for a left turn.
        let s = if turn > 0.0 { 1.0 } else { -1.0 };
        let denom = half * half + dot(m1, m2);
        let mut q = v;
        if denom > 0.0 {
            let miter = add(v, scale(add(m1, m2), s * half * half / denom));
            let along = dot(sub(miter, v), d1).abs() / l1;
            if along <= l1 / 2.0 && along <= l2 / 2.0 {
                q = miter;
            }
        }
        let side = if s > 0.0 { 0 } else { 1 };
        segments[i].4[2 + side] = q;
        segments[j].4[side] = q;
        fans.push([q, sub(v, scale(m1, s)), sub(v, scale(m2, s))]);
    }
    let mut out = Vec::new();
    for &(.., [sl, sr, el, er]) in &segments {
        out.push([sl, sr, er]);
        out.push([sl, er, el]);
    }
    out.extend(fans);
    out
}

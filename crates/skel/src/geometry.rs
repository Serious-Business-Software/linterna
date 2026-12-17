//! Skinning and geometry (rule 18): mesh vertices from the pose's bones, regions as quads, colours, and the list of
//! what each visible slot draws, in draw order, in flipped skeleton space.

use crate::curve::round_div;
use crate::data::{Attachment, MeshVertices};
use crate::pose::Pose;
use crate::skeleton::Skeleton;
use fixed::{Affine, Fx, Sat, Vec2Fx};
use game::{Rgba, SpriteId};

/// What one visible slot draws: its image, points in skeleton space, uvs and triangles as stored, and its colour
/// (slot colour times attachment colour).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeometryItem {
    pub slot: u16,
    pub sprite: Option<SpriteId>,
    pub frame: u16,
    pub points: Vec<Vec2Fx>,
    pub uvs: Vec<[u16; 2]>,
    pub triangles: Vec<[u16; 3]>,
    pub color: Rgba,
}

/// Every visible slot's geometry, in draw order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Geometry {
    pub items: Vec<GeometryItem>,
}

/// `a * b / 255` per channel, rounded to nearest, ties to even.
pub(crate) fn tint(a: Rgba, b: Rgba) -> Rgba {
    let m = |x: u8, y: u8| round_div(i128::from(x) * i128::from(y), 255) as u8;
    Rgba::new(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
}

/// A mesh's vertices in skeleton space: plain ones through `slot_bone` plus their deform offsets; weighted ones as
/// the weighted sum of their bones' transforms, summed in `i128` and saturated, plus their offsets, which are in
/// skeleton space and so go through the flips `flip` (rule 18).
pub fn skin_points(
    vertices: &MeshVertices,
    slot_bone: Affine,
    bones: &[Affine],
    offsets: Option<&[Vec2Fx]>,
    flip: Affine,
    sat: &mut Sat,
) -> Vec<Vec2Fx> {
    let offset = |i: usize| {
        offsets
            .and_then(|o| o.get(i))
            .copied()
            .unwrap_or(Vec2Fx::ZERO)
    };
    match vertices {
        MeshVertices::Plain(points) => points
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let o = offset(i);
                let local = Vec2Fx::new(p.x.add_sat_c(o.x, sat), p.y.add_sat_c(o.y, sat));
                slot_bone.apply_c(local, sat)
            })
            .collect(),
        MeshVertices::Weighted(list) => list
            .iter()
            .enumerate()
            .map(|(i, influences)| {
                let (mut x, mut y) = (0i128, 0i128);
                for (bone, p, w) in influences {
                    let m = bones
                        .get(usize::from(*bone))
                        .copied()
                        .unwrap_or(Affine::IDENTITY);
                    let q = m.apply_c(*p, sat);
                    x += i128::from(q.x.raw()) * i128::from(w.raw());
                    y += i128::from(q.y.raw()) * i128::from(w.raw());
                }
                let o = flip.apply_vector_c(offset(i), sat);
                let x = sat.narrow_wide((x >> 16) + i128::from(o.x.raw()));
                let y = sat.narrow_wide((y >> 16) + i128::from(o.y.raw()));
                Vec2Fx::new(x, y)
            })
            .collect(),
    }
}

/// A region's quad: its `half` extent under `bone * local`, counter-clockwise from the bottom left, uvs at the
/// frame's corners (v runs down the image), as two triangles.
fn quad(bone: Affine, local: Affine, half: Vec2Fx, sat: &mut Sat) -> (Vec<Vec2Fx>, Vec<[u16; 2]>) {
    let m = bone.then_c(local, sat);
    let (nx, ny) = (
        Fx::ZERO.sub_sat_c(half.x, sat),
        Fx::ZERO.sub_sat_c(half.y, sat),
    );
    let corners = [(nx, ny), (half.x, ny), (half.x, half.y), (nx, half.y)];
    let points = corners
        .iter()
        .map(|&(x, y)| m.apply_c(Vec2Fx::new(x, y), sat));
    let uvs = vec![[0, 65535], [65535, 65535], [65535, 0], [0, 0]];
    (points.collect(), uvs)
}

impl Pose {
    /// What every visible slot draws (rule 18): in draw order, each slot whose attachment (through `skeleton`'s
    /// skin set) is a region or mesh and whose colour's alpha is above 0.
    pub fn geometry(&self, skeleton: &Skeleton) -> Geometry {
        let data = skeleton.data().data();
        let skins = skeleton.skin_indices();
        let flip = skeleton.flip();
        let mut sat = Sat::default();
        let mut items = Vec::new();
        for &slot in &self.draw_order {
            let s = usize::from(slot);
            let (Some(pose), Some(slot_data)) = (self.slots.get(s), data.slots.get(s)) else {
                continue;
            };
            let Some(name) = pose.attachment.as_deref() else {
                continue;
            };
            let Some((skin, attachment)) = data.resolve(&skins, slot, name) else {
                continue;
            };
            let bone = self
                .bones
                .get(usize::from(slot_data.bone))
                .copied()
                .unwrap_or(Affine::IDENTITY);
            let deform = self.deforms.get(s).and_then(Option::as_ref);
            let deform = deform.filter(|d| d.skin == skin && d.attachment == name);
            let offsets = deform.map(|d| d.offsets.as_slice());
            let (sprite, frame, points, uvs, triangles, color) = match attachment {
                Attachment::Region {
                    sprite,
                    frame,
                    local,
                    half,
                    color,
                } => {
                    let (points, uvs) = quad(bone, local.to_affine_c(&mut sat), *half, &mut sat);
                    (
                        sprite,
                        *frame,
                        points,
                        uvs,
                        vec![[0, 1, 2], [0, 2, 3]],
                        *color,
                    )
                }
                Attachment::Mesh {
                    sprite,
                    frame,
                    uvs,
                    triangles,
                    vertices,
                    color,
                    ..
                } => {
                    let points = skin_points(vertices, bone, &self.bones, offsets, flip, &mut sat);
                    (
                        sprite,
                        *frame,
                        points,
                        uvs.clone(),
                        triangles.clone(),
                        *color,
                    )
                }
                _ => continue,
            };
            let color = tint(pose.color, color);
            if color.a == 0 {
                continue;
            }
            items.push(GeometryItem {
                slot,
                sprite: sprite.id,
                frame,
                points,
                uvs,
                triangles,
                color,
            });
        }
        Geometry { items }
    }
}

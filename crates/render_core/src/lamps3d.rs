//! Which point and spot lights ("lamps") of a camera's view cast shadows, and the maps that each of them has. All maps
//! are squares of one depth texture: a lamp has a block of 3 by 2 faces in it. Everything is relative to the camera.

use crate::view3d::ClipView;

/// How far a surface looks up beside its own place, in texels: `1.5 * (1.25 - dot(n, l))` at most.
pub const LARGEST_MOVE: f32 = 1.875;
/// A map begins at this share of the lamp's range. Nearer things cast nothing.
const NEAR: f64 = 0.01;
/// The narrowest cone that a map is made for, in degrees.
const NARROWEST: f64 = 1.0;
/// The ways that the faces of a point lamp look, and which way is up in each.
const WAYS: [([f64; 3], [f64; 3]); 6] = [
    ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
    ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
];

/// The cone of a spot light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone3d {
    /// The way it shines, of length 1. A spot without one is all zeros.
    pub way: [f32; 3],
    /// The cosine of the angle from its middle to its edge.
    pub outer_cos: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp3d {
    pub place: [f32; 3],
    pub range: f32,
    /// The intensity times the largest of the linear colour channels.
    pub strength: f32,
    /// `None` for a point light.
    pub cone: Option<Cone3d>,
    /// Whether it was drawn with `shadows: true`.
    pub casts: bool,
}

/// One map: a square in the atlas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampFace3d {
    /// From a place relative to the lamp to clip space, as columns.
    pub matrix: [[f32; 4]; 4],
    /// Left, top, width and height in texels.
    pub rect: [u32; 4],
    /// How large a texel is at distance 1.
    pub texel: f32,
    axes: FaceAxes,
}

/// To the right, up and ahead, and half the width of the map at distance 1.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FaceAxes([[f64; 3]; 3], f64);

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [[1, 2], [2, 0], [0, 1]].map(|[i, j]| a[i] * b[j] - a[j] * b[i])
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let length = dot(a, a).sqrt().max(1e-30);
    a.map(|v| v / length)
}

/// How much a lamp matters in the picture, 0 when it cannot cast.
fn score(view: &ClipView, lamp: &Lamp3d) -> f64 {
    let (range, strength) = (f64::from(lamp.range), f64::from(lamp.strength));
    let aimed = lamp.cone.is_none_or(|c| c.way != [0.0; 3]);
    if !lamp.casts || !aimed || range <= 0.0 || strength <= 0.0 {
        return 0.0;
    }
    let place = lamp.place.map(f64::from);
    let distance = dot(place, place).sqrt();
    range * strength.sqrt() / (distance + range * 0.25) * view.ball_inside(place, range)
}

/// The lamps that cast, by their place in `lamps`, which is also their order, and how strong their shadows are. Nearly as
/// good as the best one without a place means weak, so that no shadow is there in one frame and gone in the next.
pub fn cast_shares(view: &ClipView, lamps: &[Lamp3d], most: usize) -> Vec<(usize, f32)> {
    let scores = lamps.iter().map(|lamp| score(view, lamp)).enumerate();
    let mut ranked: Vec<(usize, f64)> = scores.filter(|s| s.1 > 0.0).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let left_out = ranked.get(most).map(|s| s.1);
    ranked.truncate(most);
    ranked.sort_by_key(|s| s.0);
    let share = |score: f64| match left_out {
        Some(best) => ((score / best - 1.0) * 10.0).clamp(0.0, 1.0) as f32,
        None => 1.0,
    };
    ranked.into_iter().map(|(k, s)| (k, share(s))).collect()
}

/// The size of the texture with places for so many lamps. It is always two blocks wide, which shaders count on.
pub fn atlas_size(lamps: u32, side: u32) -> [u32; 2] {
    [6 * side, lamps.div_ceil(2) * 2 * side]
}

/// The side of a face, halved until the atlas fits a device with textures up to `largest` wide.
pub fn face_side(lamps: u32, side: u32, largest: u32) -> u32 {
    let mut side = side;
    while side > 16 && atlas_size(lamps, side).iter().any(|&v| v > largest) {
        side /= 2;
    }
    side
}

/// The maps of the lamp with the place `block` among those that cast: one for a spot, and six for a point light or a
/// spot wider than 60 degrees.
pub fn lamp_faces(lamp: &Lamp3d, block: u32, side: u32) -> Vec<LampFace3d> {
    let corner = [block % 2 * 3 * side, block / 2 * 2 * side];
    let range = f64::from(lamp.range);
    if let Some(cone) = lamp.cone.filter(|c| c.outer_cos >= 0.5 - 1e-6) {
        let way = unit(cone.way.map(f64::from));
        let up = match way[1].abs() > 0.9 {
            true => [1.0, 0.0, 0.0],
            false => [0.0, 1.0, 0.0],
        };
        let cos = f64::from(cone.outer_cos).min(NARROWEST.to_radians().cos());
        let band = (f64::from(LARGEST_MOVE) / (cos * cos) + 1.0).ceil();
        let wide = f64::from(2 * side);
        let half = (1.0 - cos * cos).sqrt() / cos * wide / (wide - 2.0 * band);
        let rect = [corner[0], corner[1], 2 * side, 2 * side];
        return vec![face(way, up, half, rect, range)];
    }
    let half = f64::from(side) / f64::from(side - 4);
    let one = |((way, up), k): (([f64; 3], [f64; 3]), u32)| {
        let at = [corner[0] + k % 3 * side, corner[1] + k / 3 * side];
        face(way, up, half, [at[0], at[1], side, side], range)
    };
    WAYS.into_iter().zip(0..).map(one).collect()
}

/// A map that looks along `way`, with the hand of a camera, since a mirrored one would show the wrong sides of things.
fn face(way: [f64; 3], up: [f64; 3], half: f64, rect: [u32; 4], range: f64) -> LampFace3d {
    let right = unit(cross(way, up));
    let up = cross(right, way);
    let depth = 1.0 / (1.0 - NEAR);
    let column = |k: usize| [right[k] / half, up[k] / half, way[k] * depth, way[k]];
    let end = [0.0, 0.0, -NEAR * range * depth, 0.0];
    LampFace3d {
        matrix: [column(0), column(1), column(2), end].map(|c| c.map(|v| v as f32)),
        rect,
        texel: (2.0 * half / f64::from(rect[2])) as f32,
        axes: FaceAxes([right, up, way], half),
    }
}

/// Whether anything in the picture can look up this map. With `anywhere`, things are looked up outside the picture too,
/// and only the cone of a spot with six maps can rule one out.
pub fn face_matters(
    view_proj: &[[f32; 4]; 4],
    lamp: &Lamp3d,
    face: &LampFace3d,
    anywhere: bool,
) -> bool {
    let largest = LARGEST_MOVE * face.texel;
    if let Some(cone) = lamp.cone {
        let way = unit(cone.way.map(f64::from));
        let edge = f64::from(cone.outer_cos).clamp(-1.0, 1.0).acos() + 2.0 * f64::from(largest);
        if face.axes.nearest_cos(way).clamp(-1.0, 1.0).acos() > edge {
            return false;
        }
    }
    let view = ClipView::wider(view_proj, [0.0; 2], largest * lamp.range);
    let ahead = f64::from(lamp.range) * (1.0 + f64::from(largest));
    let place = lamp.place.map(f64::from);
    let corners = face.axes.corners().map(|c| c.map(|v| v * ahead));
    let [a, b, c, d] = corners.map(|corner| [0, 1, 2].map(|k| place[k] + corner[k]));
    anywhere || !view.hides_all(&[place, a, b, c, d])
}

impl FaceAxes {
    /// The corners of the map at distance 1 ahead, in order around it.
    fn corners(&self) -> [[f64; 3]; 4] {
        let FaceAxes([right, up, way], half) = *self;
        let at = |x: f64, y: f64| [0, 1, 2].map(|k| way[k] + half * (x * right[k] + y * up[k]));
        [at(1.0, 1.0), at(-1.0, 1.0), at(-1.0, -1.0), at(1.0, -1.0)]
    }

    /// The cosine between `way` and the nearest way to it in the map.
    fn nearest_cos(&self, way: [f64; 3]) -> f64 {
        let corners = self.corners();
        let pairs = [0, 1, 2, 3].map(|k| (corners[k], corners[(k + 1) % 4]));
        // Around the map this way, the cross products lead out of it.
        if pairs.iter().all(|&(a, b)| dot(cross(a, b), way) <= 0.0) {
            return 1.0;
        }
        let edge = |(a, b): ([f64; 3], [f64; 3])| {
            let out = unit(cross(a, b));
            let off = dot(out, way);
            let flat = [0, 1, 2].map(|k| way[k] - off * out[k]);
            let between = dot(cross(a, flat), out) > 0.0 && dot(cross(flat, b), out) > 0.0;
            let ends = dot(unit(a), way).max(dot(unit(b), way));
            if between {
                dot(flat, flat).sqrt().max(ends)
            } else {
                ends
            }
        };
        pairs.map(edge).into_iter().fold(-1.0, f64::max)
    }
}

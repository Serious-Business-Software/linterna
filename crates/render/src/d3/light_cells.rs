//! Which lights reach which part of a camera's view, so that a pixel adds up only those near it. The view is cut into
//! cells, and each has one bit for every light. A list may name a light that does not reach, and never misses one that
//! does, so the picture is the sum over all lights.

use game::d3::{DrawItem3d, DrawList3d, Light3dKind};
use render_core::frame3d::Frame3d;
use render_core::palette::srgb_to_linear;

/// The most point and spot lights in one camera's view.
pub const MAX_LIGHTS: usize = 128;
/// Cells across, up and along the view.
pub const CELLS: [usize; 3] = [16, 9, 24];
/// The texture that shaders read all of this from. Whole numbers, because every device can read those.
pub const TEXTURE_SIZE: [u32; 2] = [256, 16];
/// Where the lights start in the texture. The texels before them are the header.
pub const FIRST_LIGHT: usize = 16;
pub const FIRST_CELL: usize = FIRST_LIGHT + 4 * MAX_LIGHTS;

/// A light as shaders read it: its place and range; its colour and strength; the way a spot shines and the cosine of its
/// inner cone; the cosine of its outer cone, then 1 for a spot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellLight(pub [[f32; 4]; 4]);

pub struct LightCells {
    /// The whole texture. The first texel is where the cells along the view start, how many there are for each step of
    /// depth (or of its base 2 logarithm, for a perspective camera), the number of lights, and 1 for perspective.
    pub texels: Vec<[u32; 4]>,
    /// How many lights in view were too many.
    pub left_out: usize,
    /// Which of the lights these are, in the order of the texture.
    pub kept: Vec<usize>,
}

/// A camera as the cells need it, in 64 bits.
struct View {
    axes: [[f64; 3]; 3],
    scale: [f64; 2],
    /// How far ahead the view begins and ends.
    ends: [f64; 2],
    perspective: bool,
}

/// The ball of a light: how far to the right, up and ahead of the camera it is, and its radius.
#[derive(Clone, Copy)]
struct Ball([f64; 3], f64);

impl View {
    fn new(f: &Frame3d) -> View {
        let axes = [0, 1, 2].map(|c| [0, 1, 2].map(|r| f64::from(f.camera_rot[c][r])));
        let along =
            |r: usize| (0..3).map(move |k| f64::from(f.camera_view_proj[k][r]) * axes[r][k]);
        let perspective = f.camera_view_proj[3][3] <= 0.5;
        // Depth in the picture is `start - slope * ahead`, over `ahead` for perspective: 0 where the view begins, 1 where it ends.
        let (slope, start) = (along(2).sum::<f64>(), f64::from(f.camera_view_proj[3][2]));
        let end = match perspective {
            true if slope < -1.0 => start / (slope + 1.0),
            true => f64::MAX,
            false => (start - 1.0) / slope,
        };
        View {
            axes,
            scale: [along(0).sum(), along(1).sum()],
            ends: [start / slope, end],
            perspective,
        }
    }

    /// A little larger than the light, so that rounding in the shader finds no cell without it.
    fn ball(&self, light: &CellLight) -> Ball {
        let [x, y, z, range] = light.0[0].map(f64::from);
        let on = |a: [f64; 3]| a[0] * x + a[1] * y + a[2] * z;
        let at = [on(self.axes[0]), on(self.axes[1]), -on(self.axes[2])];
        let far = (x * x + y * y + z * z).sqrt();
        Ball(at, range.max(1e-3) * 1.01 + far * 1e-4)
    }

    /// Whether a ball reaches between two of the planes that cut the picture, given as places from -1 to 1 across it.
    fn between(&self, Ball(at, r): Ball, side: usize, [low, high]: [f64; 2]) -> bool {
        let scale = self.scale[side];
        let past = |place: f64| match self.perspective {
            true => (scale * at[side] - place * at[2]) / scale.hypot(place),
            false => at[side] - place / scale,
        };
        (low <= -1.0 || past(low) > -r) && (high >= 1.0 || past(high) < r)
    }

    fn in_view(&self, ball: Ball) -> bool {
        let almost = 1.0 - 1e-9;
        let (depth, [begin, end]) = (ball.0[2], self.ends);
        // A little further than the end, which 32 bits hold less exactly the further it is.
        let within = depth + ball.1 > begin && depth - ball.1 < end + end.abs() * 0.01;
        let inside = |side, place: f64| {
            self.between(ball, side, [-1.0, place]) && self.between(ball, side, [-place, 1.0])
        };
        within && inside(0, almost) && inside(1, almost)
    }

    /// Where the cells along the view start, and how many there are for each step of depth or its logarithm.
    fn slices(&self, balls: &[Ball]) -> [f64; 2] {
        let near = balls.iter().map(|b| b.0[2] - b.1).fold(f64::MAX, f64::min);
        let far = balls.iter().map(|b| b.0[2] + b.1).fold(f64::MIN, f64::max);
        let [near, far] = match self.perspective {
            _ if balls.is_empty() => [0.0, 1.0],
            true => {
                let far = far.max(1e-3);
                [near.max(far * 1e-3).log2(), far.log2()]
            }
            false => [near, far],
        };
        [near, CELLS[2] as f64 / (far - near).max(1e-3)]
    }

    /// The cells along the view, first to last, that a ball reaches.
    fn along(&self, Ball(at, r): Ball, [first, scale]: [f64; 2]) -> [usize; 2] {
        [at[2] - r, at[2] + r].map(|depth| {
            let depth = match self.perspective {
                true => depth.max(1e-9).log2(),
                false => depth,
            };
            ((depth - first) * scale).clamp(0.0, CELLS[2] as f64 - 1.0) as usize
        })
    }
}

/// The lists for one camera. When there are more than [`MAX_LIGHTS`], those that its view does not reach go first.
pub fn light_cells(f: &Frame3d, lights: &[CellLight]) -> LightCells {
    let view = View::new(f);
    let with_ball = |(at, l): (usize, &CellLight)| (*l, view.ball(l), at);
    let mut kept: Vec<(CellLight, Ball, usize)> =
        lights.iter().enumerate().map(with_ball).collect();
    if kept.len() > MAX_LIGHTS {
        kept.retain(|k| view.in_view(k.1));
    }
    let left_out = kept.len().saturating_sub(MAX_LIGHTS);
    kept.truncate(MAX_LIGHTS);
    let balls: Vec<Ball> = kept.iter().map(|k| k.1).collect();
    let slices = view.slices(&balls);
    let [width, height] = TEXTURE_SIZE.map(|n| n as usize);
    let mut texels = vec![[0; 4]; width * height];
    let kind = f32::from(u8::from(view.perspective));
    let [first, scale] = slices.map(|v| v as f32);
    texels[0] = [first, scale, kept.len() as f32, kind].map(f32::to_bits);
    for (k, (light, ball, _)) in kept.iter().enumerate() {
        for (i, part) in light.0.iter().enumerate() {
            texels[FIRST_LIGHT + 4 * k + i] = part.map(f32::to_bits);
        }
        let reached = |side: usize| {
            let cut = move |i: usize| i as f64 / CELLS[side] as f64 * 2.0 - 1.0;
            let view = &view;
            (0..CELLS[side]).filter(move |&i| view.between(*ball, side, [cut(i), cut(i + 1)]))
        };
        let across: Vec<usize> = reached(0).collect();
        let [near, far] = view.along(*ball, slices);
        for up in reached(1) {
            for slice in near..=far {
                let row = FIRST_CELL + CELLS[0] * (up + CELLS[1] * slice);
                for &column in &across {
                    texels[row + column][k / 32] |= 1 << (k % 32);
                }
            }
        }
    }
    LightCells {
        texels,
        left_out,
        kept: kept.iter().map(|k| k.2).collect(),
    }
}

pub(super) fn norm3(v: fixed::Vec3Fx) -> [f32; 3] {
    let [x, y, z] = [v.x, v.y, v.z].map(|v| v.0 as f32 / 65536.0);
    let l = (x * x + y * y + z * z).sqrt().max(1e-6);
    [x / l, y / l, z / l]
}

/// The point and spot lights of a scene, as shaders read them.
pub fn cell_lights(list: &DrawList3d, f3d: &Frame3d) -> Vec<CellLight> {
    let fx = |v: fixed::Fx| v.0 as f32 / 65536.0;
    let cos = |a: fixed::Angle| {
        ((a.bits() as f64 / 4_294_967_296.0) * std::f64::consts::TAU).cos() as f32
    };
    let light = |&(item, [x, y, z]): &(u32, [f32; 3])| {
        let mut light = [[0.0; 4]; 4];
        let DrawItem3d::Light {
            kind,
            color,
            intensity,
            ..
        } = list.items()[item as usize].2
        else {
            return CellLight(light);
        };
        let [r, g, b] = [color.rgba().r, color.rgba().g, color.rgba().b].map(srgb_to_linear);
        light[1] = [r, g, b, fx(intensity)];
        match kind {
            Light3dKind::Point { range, .. } => light[0] = [x, y, z, fx(range)],
            Light3dKind::Spot {
                direction,
                range,
                inner_cone,
                outer_cone,
                ..
            } => {
                let [dx, dy, dz] = norm3(direction);
                light[0] = [x, y, z, fx(range)];
                light[2] = [dx, dy, dz, cos(inner_cone)];
                light[3] = [cos(outer_cone), 1.0, 0.0, 0.0];
            }
            Light3dKind::Directional { .. } => {}
        }
        CellLight(light)
    };
    f3d.lights.0.iter().map(light).collect()
}

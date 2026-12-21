//! Turns placed quads and triangles into batches for a canvas.

use crate::{Canvas, TextureId, Triangles, Vertex};
use game::BlendMode;
use render_core::frame::MIN_QUAD_PIXELS;

/// How far past a tie a snapped edge or texel is pushed, as the GPU renderer does (`atlas.wgsl`).
const TIE: f32 = 0.015625;
/// The sides of an ellipse drawn as triangles.
const SIDES: usize = 48;

/// Where one pass draws: a camera's view over an area of the scene, and the scene over the output.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    /// Units from the middle of the view to its right and top edges.
    pub half: [f32; 2],
    /// `[x, y, w, h]` in pixels of the scene.
    pub area: [u32; 4],
    pub zoom: Zoom,
}

/// The scene over the output: an output pixel is `offset + scale * scene pixel`. Not 1 only for a fixed resolution.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Zoom {
    pub offset: [f32; 2],
    pub scale: [f32; 2],
}

impl Zoom {
    pub const NONE: Zoom = Zoom {
        offset: [0.0; 2],
        scale: [1.0; 2],
    };

    /// Whole scene pixels `[x, y, w, h]` as output pixels, cut at the output's left and top edges.
    pub fn rect(&self, [x, y, w, h]: [u32; 4]) -> [u32; 4] {
        let at = |v: u32, axis: usize| {
            (self.offset[axis] + self.scale[axis] * v as f32)
                .round()
                .max(0.0) as u32
        };
        let [left, top] = [at(x, 0), at(y, 1)];
        let (right, bottom) = (at(x.saturating_add(w), 0), at(y.saturating_add(h), 1));
        [left, top, right - left, bottom - top]
    }
}

impl Place {
    /// `rel`, in units from the middle of the view and y up, as an output pixel.
    fn pixel(&self, rel: [f32; 2], snap: bool) -> [f32; 2] {
        let [x, y, w, h] = self.area.map(|v| v as f32);
        let mut at = [
            (rel[0] / self.half[0] * 0.5 + 0.5) * w,
            (0.5 - rel[1] / self.half[1] * 0.5) * h,
        ];
        if snap {
            at = at.map(|v| (v - (0.5 + TIE)).ceil());
        }
        let (z, at) = (&self.zoom, [x + at[0], y + at[1]]);
        [0, 1].map(|i| z.offset[i] + z.scale[i] * at[i])
    }

    /// The units one scene pixel covers on each axis.
    fn unit(&self) -> [f32; 2] {
        let size = [self.area[2], self.area[3]];
        [0, 1].map(|i| 2.0 * self.half[i] / size[i].max(1) as f32)
    }
}

/// A box to draw: turned by `angle` (radians, counterclockwise), showing `uv` (left, top, right, bottom in texels).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Quad {
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub angle: f32,
    pub uv: [f32; 4],
    pub color: [f32; 4],
    /// A screen item kept to whole pixels.
    pub snap: bool,
}

/// What a run of triangles shares.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Style {
    pub texture: Option<TextureId>,
    pub clip: [u32; 4],
    pub blend: BlendMode,
}

/// Collects triangles and hands them to the canvas whenever their style changes.
#[derive(Default)]
pub(crate) struct Pen {
    vertices: Vec<Vertex>,
    style: Style,
}

impl Pen {
    /// Forgets what an earlier picture left behind when it failed part way.
    pub fn restart(&mut self) {
        self.vertices.clear();
    }

    pub fn style(&mut self, canvas: &mut impl Canvas, style: Style) {
        if style != self.style {
            self.flush(canvas);
            self.style = style;
        }
    }

    pub fn flush(&mut self, canvas: &mut impl Canvas) {
        let Style {
            texture,
            clip,
            blend,
        } = self.style;
        if !self.vertices.is_empty() && clip[2] > 0 && clip[3] > 0 {
            canvas.triangles(&Triangles {
                vertices: &self.vertices,
                texture,
                clip,
                blend,
            });
        }
        self.vertices.clear();
    }

    /// One triangle, its corners in units from the middle of the view.
    pub fn triangle(&mut self, place: &Place, corners: [Vertex; 3], snap: bool) {
        self.vertices.extend(corners.map(|c| Vertex {
            pos: place.pixel(c.pos, snap),
            ..c
        }));
    }

    pub fn quad(&mut self, place: &Place, q: &Quad) {
        let (unit, (sin, cos)) = (place.unit(), q.angle.sin_cos());
        // Never smaller than the GPU renderer draws it.
        let half = [0, 1].map(|i| q.half[i].max(unit[i] * MIN_QUAD_PIXELS / 2.0));
        let lean = if q.snap { TIE } else { 0.0 };
        let corner = |x: f32, y: f32| {
            let (lx, ly) = ((x * 2.0 - 1.0) * half[0], (1.0 - y * 2.0) * half[1]);
            let [left, top, right, bottom] = q.uv;
            Vertex {
                pos: [
                    q.center[0] + lx * cos - ly * sin,
                    q.center[1] + lx * sin + ly * cos,
                ],
                uv: [
                    left + (right - left) * x + lean,
                    top + (bottom - top) * y + lean,
                ],
                color: q.color,
            }
        };
        let [a, b, c, d] = [
            corner(0.0, 1.0),
            corner(1.0, 1.0),
            corner(1.0, 0.0),
            corner(0.0, 0.0),
        ];
        self.triangle(place, [a, b, c], q.snap);
        self.triangle(place, [a, c, d], q.snap);
    }

    /// The ellipse inside a box, its rim fading out over one pixel.
    pub fn ellipse(&mut self, place: &Place, center: [f32; 2], half: [f32; 2], color: [f32; 4]) {
        let unit = place.unit();
        let inner = [0, 1].map(|i| (half[i] - unit[i]).max(0.0));
        let gone = [color[0], color[1], color[2], 0.0];
        let at = |side: usize, half: [f32; 2]| {
            let turn = (side % SIDES) as f32 / SIDES as f32 * std::f32::consts::TAU;
            let (sin, cos) = turn.sin_cos();
            [center[0] + half[0] * cos, center[1] + half[1] * sin]
        };
        let corner = |pos, color| Vertex {
            pos,
            uv: [0.0; 2],
            color,
        };
        for side in 0..SIDES {
            let next = side + 1;
            let [a, b] = [side, next].map(|s| corner(at(s, inner), color));
            let [c, d] = [side, next].map(|s| corner(at(s, half), gone));
            self.triangle(place, [corner(center, color), a, b], false);
            self.triangle(place, [a, c, d], false);
            self.triangle(place, [a, d, b], false);
        }
    }
}

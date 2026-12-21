//! A canvas drawn by the processor into memory: the engine's reference for what a [`Canvas`] must do, and a way to
//! draw a game where there is no graphics chip at all.

use crate::{Canvas, RenderError, TextureId, Triangles, Vertex};
use game::{BlendMode, Rgba};
use render_core::image::RgbaImage;
use render_core::palette::{linear_to_srgb, srgb_to_linear};
use std::collections::HashMap;

/// Steps per pixel that corners are rounded to, as graphics chips do, so edges are exact.
const STEPS: f32 = 256.0;
/// Corners further out than this many pixels are moved in to it.
const FAR: f32 = 2_097_152.0;

/// See the module's own words.
pub struct SoftCanvas {
    picture: RgbaImage,
    shown: bool,
    textures: HashMap<TextureId, RgbaImage>,
    blend_modes: bool,
    /// Every sRGB byte in linear light.
    linear: [f32; 256],
}

impl Default for SoftCanvas {
    fn default() -> SoftCanvas {
        SoftCanvas::new()
    }
}

impl SoftCanvas {
    /// A canvas that draws every blend mode.
    pub fn new() -> SoftCanvas {
        SoftCanvas {
            picture: RgbaImage {
                width: 0,
                height: 0,
                pixels: Vec::new(),
            },
            shown: false,
            textures: HashMap::new(),
            blend_modes: true,
            linear: std::array::from_fn(|b| srgb_to_linear(b as u8)),
        }
    }

    /// The least a system can be: see-through triangles and nothing more.
    pub fn plain() -> SoftCanvas {
        SoftCanvas {
            blend_modes: false,
            ..SoftCanvas::new()
        }
    }

    fn triangle(&mut self, corners: &[Vertex], batch: &Triangles) {
        let texture = match batch.texture {
            None => None,
            Some(id) => match self.textures.get(&id) {
                Some(t) => Some(t),
                None => return,
            },
        };
        let [mut a, mut b, c] = [corners[0], corners[1], corners[2]];
        let Some([mut pa, mut pb, pc]) = steps([a.pos, b.pos, c.pos]) else {
            return;
        };
        let mut area = edge(pa, pb, pc);
        if area == 0 {
            return;
        }
        if area < 0 {
            (a, b, pa, pb, area) = (b, a, pb, pa, -area);
        }
        let Some([left, top, right, bottom]) = self.bounds([pa, pb, pc], batch.clip) else {
            return;
        };
        // The weight of each corner is the area of the triangle opposite it. A pixel on an edge belongs to the
        // triangle whose top or left edge it is.
        let sides = [(pb, pc), (pc, pa), (pa, pb)];
        let bias = sides.map(|(p, q)| i64::from(!top_or_left(p, q)));
        let corners = [a, b, c];
        for y in top..bottom {
            for x in left..right {
                let at = [x, y].map(|v| i64::from(v) * STEPS as i64 + STEPS as i64 / 2);
                let weights = sides.map(|(p, q)| edge(p, q, at));
                if weights.iter().zip(bias).any(|(w, b)| w - b < 0) {
                    continue;
                }
                let part = weights.map(|w| (w as f64 / area as f64) as f32);
                let mix = |f: fn(&Vertex) -> [f32; 4]| -> [f32; 4] {
                    let [a, b, c] = corners.each_ref().map(f);
                    std::array::from_fn(|i| a[i] * part[0] + b[i] * part[1] + c[i] * part[2])
                };
                let mut color = mix(|v| v.color);
                if let Some(t) = texture {
                    let uv = mix(|v| [v.uv[0], v.uv[1], 0.0, 0.0]);
                    let texel = sample(t, [uv[0], uv[1]]);
                    for i in 0..3 {
                        color[i] *= self.linear[usize::from(texel[i])];
                    }
                    color[3] *= f32::from(texel[3]) / 255.0;
                }
                if color[3] > 0.0 {
                    let i = (y as usize * self.picture.width as usize + x as usize) * 4;
                    let under = &mut self.picture.pixels[i..i + 4];
                    blend(under, color, batch.blend, &self.linear);
                }
            }
        }
    }

    /// The pixels `[left, top, right, bottom]` that a triangle can touch inside `clip` and the picture.
    fn bounds(&self, p: [[i64; 2]; 3], clip: [u32; 4]) -> Option<[u32; 4]> {
        let size = [self.picture.width, self.picture.height];
        let side = |axis: usize| {
            let low = p.iter().map(|p| p[axis]).min().unwrap_or(0);
            let high = p.iter().map(|p| p[axis]).max().unwrap_or(0);
            let end = i64::from(clip[axis].saturating_add(clip[axis + 2]).min(size[axis]));
            let low = low.div_euclid(STEPS as i64).max(i64::from(clip[axis]));
            let high = (high.div_euclid(STEPS as i64) + 1).min(end);
            (low < high).then_some((low as u32, high as u32))
        };
        let ((left, right), (top, bottom)) = (side(0)?, side(1)?);
        Some([left, top, right, bottom])
    }
}

/// Corners in whole steps, or `None` for a triangle with no place.
fn steps(corners: [[f32; 2]; 3]) -> Option<[[i64; 2]; 3]> {
    let placed = corners.iter().flatten().all(|v| !v.is_nan());
    placed.then(|| corners.map(|p| p.map(|v| (v.clamp(-FAR, FAR) * STEPS).round() as i64)))
}

/// Twice the area of the triangle `a`, `b`, `p`: positive when `p` is to the right of `a` to `b`, y being down.
fn edge(a: [i64; 2], b: [i64; 2], p: [i64; 2]) -> i64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// Whether `a` to `b` is a top or left edge of a triangle whose area is positive.
fn top_or_left(a: [i64; 2], b: [i64; 2]) -> bool {
    b[1] < a[1] || (b[1] == a[1] && b[0] > a[0])
}

/// The nearest texel. Positions are rounded to a part of a texel first, as graphics chips do, so that a sample exactly
/// between two texels goes the same way all along an edge.
fn sample(image: &RgbaImage, uv: [f32; 2]) -> [u8; 4] {
    let round = |v: f32| (v.max(0.0) * STEPS).round() / STEPS;
    let at = |v: f32, n: u32| (round(v) as u32).min(n.saturating_sub(1));
    if image.pixels.is_empty() {
        return [0; 4];
    }
    image.pixel(at(uv[0], image.width), at(uv[1], image.height))
}

/// Puts `top` (linear light, straight alpha) over the sRGB pixel `under`.
fn blend(under: &mut [u8], top: [f32; 4], mode: BlendMode, linear: &[f32; 256]) {
    let a = top[3].min(1.0);
    for i in 0..3 {
        let (s, d) = (top[i].min(1.0) * a, linear[usize::from(under[i])]);
        let out = match mode {
            BlendMode::Alpha => s + d * (1.0 - a),
            BlendMode::Add => s + d,
            BlendMode::Multiply => s * d + d * (1.0 - a),
            BlendMode::Screen => s + d * (1.0 - s),
        };
        under[i] = linear_to_srgb(out);
    }
    let d = f32::from(under[3]) / 255.0;
    under[3] = ((a + d * (1.0 - a)) * 255.0).round() as u8;
}

impl Canvas for SoftCanvas {
    fn blend_modes(&self) -> bool {
        self.blend_modes
    }

    fn resize(&mut self, size: [u32; 2]) {
        [self.picture.width, self.picture.height] = size;
        self.picture.pixels = vec![0; size[0] as usize * size[1] as usize * 4];
        self.shown = false;
    }

    fn texture(&mut self, id: TextureId, image: &RgbaImage) -> Result<(), RenderError> {
        self.textures.insert(id, image.clone());
        Ok(())
    }

    fn begin(&mut self, clear: Rgba) {
        let clear = [clear.r, clear.g, clear.b, clear.a];
        self.picture.pixels.as_chunks_mut().0.fill(clear);
        self.shown = false;
    }

    fn triangles(&mut self, batch: &Triangles) {
        let plain = Triangles {
            blend: BlendMode::Alpha,
            ..*batch
        };
        let batch = if self.blend_modes { batch } else { &plain };
        for corners in batch.vertices.chunks_exact(3) {
            self.triangle(corners, batch);
        }
    }

    fn present(&mut self) -> Result<bool, RenderError> {
        self.shown = true;
        Ok(true)
    }

    fn read(&mut self) -> Option<RgbaImage> {
        self.shown.then(|| self.picture.clone())
    }
}

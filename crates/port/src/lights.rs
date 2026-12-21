//! Lights on a canvas that can only tint: worked out at the corners of small triangles, which blend them in between.

use render_core::frame::{Frame, ambient_linear};

/// The most parts a triangle's side is cut into for its light.
const MOST: usize = 48;

struct Light {
    at: [f32; 2],
    radius: f32,
    color: [f32; 3],
}

/// The world's light in one pass.
pub(crate) struct Lights {
    ambient: f32,
    lights: Vec<Light>,
}

impl Lights {
    /// The lights of `frame`, or `None` in full daylight, when nothing needs lighting. `linear` turns a custom
    /// colour's word into linear light.
    pub fn of(
        frame: &Frame,
        palette: &[[f32; 4]; 16],
        linear: fn(u32) -> [f32; 4],
    ) -> Option<Lights> {
        if frame.ambient == 255 {
            return None;
        }
        let light = |(i, l): (usize, &render_core::frame::LightInstance)| {
            let word = frame.light_colors.get(i).copied().unwrap_or(0);
            let [r, g, b, a] = match word {
                0 => palette[(l.packed & 15) as usize],
                word => linear(word),
            };
            let level = a * (l.packed >> 8 & 0xff) as f32 / 255.0;
            Light {
                at: l.pos,
                radius: l.radius,
                color: [r * level, g * level, b * level],
            }
        };
        Some(Lights {
            ambient: ambient_linear(frame.ambient, frame.ambient_scale) as f32,
            lights: frame.lights.iter().enumerate().map(light).collect(),
        })
    }

    /// The light at `p`, up to full daylight: the ambient level and every light that reaches it, fading as the GPU's
    /// light buffer does.
    pub fn at(&self, p: [f32; 2]) -> [f32; 3] {
        let mut sum = [self.ambient; 3];
        for l in &self.lights {
            let [x, y] = [0, 1].map(|i| (p[i] - l.at[i]) / l.radius);
            let near = (1.0 - x * x - y * y).max(0.0);
            for (s, c) in sum.iter_mut().zip(l.color) {
                *s += c * near * near;
            }
        }
        sum.map(|v| v.min(1.0))
    }

    /// How many parts each side of a triangle inside the box `low` to `high` is cut into, so that the smallest light
    /// reaching the box still looks round. No triangle is larger than `side` either way. Triangles that share a side
    /// must be given one box and one `side`.
    pub fn parts(&self, low: [f32; 2], high: [f32; 2], side: f32) -> usize {
        let reaches = |l: &&Light| {
            let gap = [0, 1].map(|i| l.at[i] - l.at[i].clamp(low[i], high[i]));
            gap[0] * gap[0] + gap[1] * gap[1] < l.radius * l.radius
        };
        let near = self.lights.iter().filter(reaches);
        let smallest = near.map(|l| l.radius).fold(f32::INFINITY, f32::min);
        ((side * 4.0 / smallest).ceil() as usize).clamp(1, MOST)
    }
}

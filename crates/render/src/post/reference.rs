//! CPU reference implementations of the built-in post passes, for comparing against the GPU (render contract,
//! conformance test 28). Each one follows its WGSL line for line in `f32`, reading the same parameter block
//! ([`super::builtin`]), on an image decoded from sRGB as an `Rgba8UnormSrgb` texture is and encoded back with
//! rounding as a render target is. `ln_source_px` is [`Linear::fetch`] and `ln_source` is [`Linear::sample`].

use super::builtin;
use crate::plan::uniforms::fx_to_f32;
use crate::readback::RgbaImage;
use game::render::PostPass;

/// What a pass knows about the frame beyond its input.
#[derive(Clone, Debug, PartialEq)]
pub struct Context {
    virtual_px: f32,
}

impl Context {
    /// `virtual_px` is `LnFrame::virtual_px`: output pixels per virtual pixel.
    pub fn new(virtual_px: f32) -> Context {
        Context { virtual_px }
    }
}

/// An image in linear light, one `[r, g, b, a]` per pixel, row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Linear {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[f32; 4]>,
}

/// `LnPostIn`: `uv` 0..1 with y down and `px` the pixel centre, within the pass's area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostIn {
    pub uv: [f32; 2],
    pub px: [f32; 2],
}

fn to_linear(c: u8) -> f32 {
    let s = f64::from(c) / 255.0;
    let l = if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    };
    l as f32
}

fn to_srgb(v: f32) -> u8 {
    let l = f64::from(v.clamp(0.0, 1.0));
    let s = if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

impl Linear {
    /// Decodes colour channels from sRGB; alpha is linear.
    pub fn decode(image: &RgbaImage) -> Linear {
        let pixels = image.pixels.chunks_exact(4);
        let pixels = pixels.map(|p| {
            [
                to_linear(p[0]),
                to_linear(p[1]),
                to_linear(p[2]),
                f32::from(p[3]) / 255.0,
            ]
        });
        Linear {
            width: image.width,
            height: image.height,
            pixels: pixels.collect(),
        }
    }

    /// Clamps each channel to 0..=1 and encodes colour to sRGB, rounding to the nearest byte.
    pub fn encode(&self) -> RgbaImage {
        let bytes = self.pixels.iter();
        let bytes = bytes.flat_map(|p| {
            [
                to_srgb(p[0]),
                to_srgb(p[1]),
                to_srgb(p[2]),
                (p[3].clamp(0.0, 1.0) * 255.0).round() as u8,
            ]
        });
        RgbaImage {
            width: self.width,
            height: self.height,
            pixels: bytes.collect(),
        }
    }

    /// One texel, with coordinates clamped to the image (`ln_source_px`).
    pub fn fetch(&self, x: i32, y: i32) -> [f32; 4] {
        let x = x.clamp(0, self.width as i32 - 1) as usize;
        let y = y.clamp(0, self.height as i32 - 1) as usize;
        self.pixels[y * self.width as usize + x]
    }

    /// Bilinear filtering at `uv`, clamped to the edge (`ln_source` with a linear sampler).
    pub fn sample(&self, uv: [f32; 2]) -> [f32; 4] {
        let x = uv[0] * self.width as f32 - 0.5;
        let y = uv[1] * self.height as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i32, y0 as i32);
        let top = mix(self.fetch(x0, y0), self.fetch(x0 + 1, y0), fx);
        let bottom = mix(self.fetch(x0, y0 + 1), self.fetch(x0 + 1, y0 + 1), fx);
        mix(top, bottom, fy)
    }

    /// Runs `f` once per pixel of a `width` by `height` area, as a fragment shader would.
    pub fn map(width: u32, height: u32, f: impl Fn(PostIn) -> [f32; 4]) -> Linear {
        let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let pixels = pixels.map(|(x, y)| {
            let px = [x as f32 + 0.5, y as f32 + 0.5];
            f(PostIn {
                uv: [px[0] / width as f32, px[1] / height as f32],
                px,
            })
        });
        Linear {
            width,
            height,
            pixels: pixels.collect(),
        }
    }
}

/// `a + (b - a) * t` per channel.
pub fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
}

/// `pass` applied to `input` on the CPU. `None` for a pass with no reference (a custom pass).
pub fn apply(pass: &PostPass, input: &RgbaImage, cx: &Context) -> Option<RgbaImage> {
    let b = builtin(pass)?;
    let p = b.params.map(|row| row.map(fx_to_f32));
    let src = Linear::decode(input);
    let out = match b.shader {
        "builtin-vignette" => vignette(&src, &p),
        "builtin-pixelate" => pixelate(&src, &p, cx),
        "builtin-chromatic" => chromatic(&src, &p, cx),
        _ => return None,
    };
    Some(out.encode())
}

fn vignette(src: &Linear, p: &[[f32; 4]; 4]) -> Linear {
    let color = p[1];
    Linear::map(src.width, src.height, |i| {
        let s = src.fetch(i.px[0].floor() as i32, i.px[1].floor() as i32);
        let (dx, dy) = (i.uv[0] - 0.5, i.uv[1] - 0.5);
        let d = (dx * dx + dy * dy).sqrt() * 2.0;
        let t = ((d - p[0][1]) * 2.0).clamp(0.0, 1.0);
        let w = p[0][0] / 255.0 * t * t * (3.0 - 2.0 * t);
        std::array::from_fn(|c| s[c] * (1.0 - w * color[3]) + color[c] * w)
    })
}

fn pixelate(src: &Linear, p: &[[f32; 4]; 4], cx: &Context) -> Linear {
    let cell = ((p[0][0] * cx.virtual_px).round_ties_even() as i32).max(1);
    Linear::map(src.width, src.height, |i| {
        let [x, y] = i.px.map(|v| v.floor() as i32);
        src.fetch(x / cell * cell + cell / 2, y / cell * cell + cell / 2)
    })
}

/// `1 / n` as `LnFrame::texel` holds it (0 for an empty side).
fn texel(n: u32) -> f32 {
    if n == 0 {
        0.0
    } else {
        (1.0 / f64::from(n)) as f32
    }
}

fn chromatic(src: &Linear, p: &[[f32; 4]; 4], cx: &Context) -> Linear {
    let texel = [texel(src.width), texel(src.height)];
    Linear::map(src.width, src.height, |i| {
        let shift: [f32; 2] =
            std::array::from_fn(|k| (i.uv[k] - 0.5) * 2.0 * p[0][0] * cx.virtual_px * texel[k]);
        let s = src.fetch(i.px[0].floor() as i32, i.px[1].floor() as i32);
        let r = src.sample([i.uv[0] + shift[0], i.uv[1] + shift[1]])[0];
        let b = src.sample([i.uv[0] - shift[0], i.uv[1] - shift[1]])[2];
        [r, s[1], b, s[3]]
    })
}

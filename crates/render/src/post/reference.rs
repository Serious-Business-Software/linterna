//! CPU reference implementations of the built-in post passes, for comparing against the GPU (render contract,
//! conformance test 28). Each one follows its WGSL line for line in `f32`, reading the same parameter block
//! ([`super::builtin`]), on an image decoded from sRGB as an `Rgba8UnormSrgb` texture is and encoded back with
//! rounding as a render target is. `ln_source_px` is [`Linear::fetch`] and `ln_source` is [`Linear::sample`].

use super::{BloomStep, BloomTexture, bloom, builtin};
use crate::plan::uniforms::fx_to_f32;
use crate::readback::RgbaImage;
use game::render::{PostPass, Quality};

/// What a pass knows about the frame beyond its input.
#[derive(Clone, Debug, PartialEq)]
pub struct Context<'a> {
    virtual_px: f32,
    screen: Option<([u32; 4], [u16; 2])>,
    extras: [Option<&'a RgbaImage>; 2],
    quality: Quality,
}

impl<'a> Context<'a> {
    /// `virtual_px` is `LnFrame::virtual_px`: output pixels per virtual pixel. No extra textures are bound, and
    /// the quality is `Full`.
    pub fn new(virtual_px: f32) -> Context<'a> {
        Context {
            virtual_px,
            screen: None,
            extras: [None, None],
            quality: Quality::Full,
        }
    }

    /// The game's screen of `size` with its frame at `frame` in the input's pixels, as the composer gives a
    /// transition (`Builtin::on_screen`, E5 rule 6).
    pub fn screen(mut self, frame: [u32; 4], size: [u16; 2]) -> Context<'a> {
        self.screen = Some((frame, size));
        self
    }

    /// The quality tier, which sets bloom's levels.
    pub fn quality(mut self, quality: Quality) -> Context<'a> {
        self.quality = quality;
        self
    }

    /// Binds `image` to extra texture slot `slot & 1` (`ln_extra0` or `ln_extra1`), such as a LUT's sprite frame.
    pub fn extra(mut self, slot: usize, image: &'a RgbaImage) -> Context<'a> {
        self.extras[slot & 1] = Some(image);
        self
    }

    /// The image in slot `slot & 1`, decoded; an unbound slot samples as transparent, as `ln_extra0` does.
    fn extra_image(&self, slot: usize) -> Linear {
        self.extras[slot & 1].map_or(Linear::transparent(), Linear::decode)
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

    /// A 1 by 1 transparent image.
    fn transparent() -> Linear {
        Linear {
            width: 1,
            height: 1,
            pixels: vec![[0.0; 4]],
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
    apply_chain(std::slice::from_ref(pass), input, cx)
}

/// `passes` applied to `input` in order, kept in linear `f32` between them as a chain keeps its steps in half floats,
/// and rounded to bytes once at the end. `None` when any pass has no reference.
pub fn apply_chain(passes: &[PostPass], input: &RgbaImage, cx: &Context) -> Option<RgbaImage> {
    let mut src = Linear::decode(input);
    for pass in passes {
        src = apply_linear(pass, &src, cx)?;
    }
    Some(src.encode())
}

fn apply_linear(pass: &PostPass, src: &Linear, cx: &Context) -> Option<Linear> {
    if let Some(steps) = bloom(pass, [src.width, src.height], cx.quality) {
        return run_bloom(&steps, src.clone());
    }
    let mut b = builtin(pass)?;
    if let Some((frame, size)) = cx.screen {
        b = b.on_screen(frame, size);
    }
    let p = b.params.map(|row| row.map(fx_to_f32));
    Some(match b.shader {
        "builtin-vignette" => vignette(src, &p),
        "builtin-pixelate" => pixelate(src, &p, cx),
        "builtin-chromatic" => chromatic(src, &p, cx),
        "builtin-grade" => grade(src, &p),
        "builtin-lut" => lut(src, &p, &cx.extra_image(0)),
        "builtin-crt" => crt(src, &p, cx),
        "builtin-color-matrix" => color_matrix(src, &p),
        "builtin-transition" => transition(src, &p),
        _ => return None,
    })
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

fn transition(src: &Linear, p: &[[f32; 4]; 4]) -> Linear {
    let color = p[1];
    let res = [src.width as f32, src.height as f32];
    let s = (res[0] / 1280.0).min(res[1] / 720.0);
    let mid = [640.0, 360.0];
    let (frame, size) = (p[2], [p[3][0], p[3][1]]);
    let placed = size[0] > 0.0;
    // Virtual pixels per pass pixel on each axis, and the virtual position of pass pixel 0.
    let k: [f32; 2] = std::array::from_fn(|a| {
        if placed {
            size[a] / frame[a + 2]
        } else {
            1.0 / s
        }
    });
    let (lo, hi): ([f32; 2], [f32; 2]) = if placed {
        (
            std::array::from_fn(|a| -frame[a] * k[a]),
            std::array::from_fn(|a| (res[a] - frame[a]) * k[a]),
        )
    } else {
        (
            std::array::from_fn(|a| mid[a] - res[a] * 0.5 / s),
            std::array::from_fn(|a| mid[a] + res[a] * 0.5 / s),
        )
    };
    let (shape, c) = ((p[0][0] + 0.5) as u32, p[0][1].clamp(0.0, 1.0));
    let centre = [p[0][2], p[0][3]];
    let cover = |on: bool| if on { 1.0 } else { 0.0 };
    Linear::map(src.width, src.height, |i| {
        let s_px = src.fetch(i.px[0].floor() as i32, i.px[1].floor() as i32);
        let v: [f32; 2] = std::array::from_fn(|a| {
            if placed {
                (i.px[a] - frame[a]) * k[a]
            } else {
                (i.px[a] - res[a] * 0.5) / s + mid[a]
            }
        });
        let w = match shape {
            0 => c,
            1 => cover(v[0] < lo[0] + c * (hi[0] - lo[0])),
            2 => cover(v[0] > hi[0] - c * (hi[0] - lo[0])),
            3 => cover(v[1] < lo[1] + c * (hi[1] - lo[1])),
            4 => cover(v[1] > hi[1] - c * (hi[1] - lo[1])),
            _ if c >= 1.0 => 1.0,
            _ => {
                let far: [f32; 2] = std::array::from_fn(|k| {
                    (lo[k] - centre[k]).abs().max((hi[k] - centre[k]).abs())
                });
                let r = (1.0 - c) * far[0].hypot(far[1]);
                let d = (v[0] - centre[0]).hypot(v[1] - centre[1]);
                (d - r).clamp(0.0, 1.0)
            }
        };
        std::array::from_fn(|k| s_px[k] * (1.0 - w * color[3]) + color[k] * w)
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

fn grade(src: &Linear, p: &[[f32; 4]; 4]) -> Linear {
    let [exposure, contrast, saturation, _] = p[0];
    let tint = p[1];
    Linear::map(src.width, src.height, |i| {
        let s = src.fetch(i.px[0].floor() as i32, i.px[1].floor() as i32);
        let c: [f32; 3] = std::array::from_fn(|k| s[k] * exposure.exp2());
        let c = c.map(|v| ((v - 0.18) * contrast + 0.18).max(0.0));
        let luma = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
        let c = c.map(|v| (luma + (v - luma) * saturation).max(0.0));
        let c: [f32; 3] = std::array::from_fn(|k| c[k] * (1.0 - tint[3] + tint[k]));
        [c[0], c[1], c[2], s[3]]
    })
}

/// The sRGB transfer function in `f32`, as `lut.wgsl` applies it.
fn lut_encode(v: f32) -> f32 {
    let c = v.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn lut(src: &Linear, p: &[[f32; 4]; 4], strip: &Linear) -> Linear {
    let at = |slice: f32, r: f32, g: f32| {
        strip.sample([
            (slice * 16.0 + r * 15.0 + 0.5) / 256.0,
            (g * 15.0 + 0.5) / 16.0,
        ])
    };
    Linear::map(src.width, src.height, |i| {
        let s = src.fetch(i.px[0].floor() as i32, i.px[1].floor() as i32);
        let [r, g, b] = [s[0], s[1], s[2]].map(lut_encode);
        let b = b * 15.0;
        let lo = b.floor();
        let graded = mix(at(lo, r, g), at((lo + 1.0).min(15.0), r, g), b - lo);
        let out = mix(s, graded, p[0][0] / 255.0);
        [out[0], out[1], out[2], s[3]]
    })
}

fn color_matrix(src: &Linear, p: &[[f32; 4]; 4]) -> Linear {
    Linear::map(src.width, src.height, |i| {
        let s = src.fetch(i.px[0].floor() as i32, i.px[1].floor() as i32);
        let row = |r: usize| (0..4).map(|k| p[r][k] * s[k]).sum::<f32>().max(0.0);
        [row(0), row(1), row(2), s[3]]
    })
}

fn crt(src: &Linear, p: &[[f32; 4]; 4], cx: &Context) -> Linear {
    let [curvature, scanlines, mask, _] = p[0];
    let stripe = (cx.virtual_px.round_ties_even() as i32).max(1);
    Linear::map(src.width, src.height, |i| {
        let q = i.uv.map(|v| v * 2.0 - 1.0);
        let bend = 1.0 + curvature * 0.25 * (q[0] * q[0] + q[1] * q[1]);
        let bent = q.map(|v| v * bend);
        if bent[0].abs() > 1.0 || bent[1].abs() > 1.0 {
            return [0.0, 0.0, 0.0, 1.0];
        }
        let uv = bent.map(|v| v * 0.5 + 0.5);
        let c = src.sample(uv);
        let line = uv[1] * src.height as f32 / cx.virtual_px;
        let scan = 0.5 + 0.5 * (line * (std::f32::consts::TAU / 3.0)).cos();
        let dim = 1.0 - scanlines / 255.0 * (1.0 - scan);
        let column = (i.px[0].floor() as i32 / stripe % 3) as usize;
        let w: [f32; 3] =
            std::array::from_fn(|k| if k == column { 1.0 } else { 1.0 - mask / 255.0 });
        [
            c[0] * dim * w[0],
            c[1] * dim * w[1],
            c[2] * dim * w[2],
            c[3],
        ]
    })
}

/// One bloom step on the CPU, drawing `step.size` pixels: `input` is the step's input texture and `extra` the
/// texture in slot 0 (transparent when `None`). `None` for a step whose shader is not part of bloom.
pub fn bloom_step(step: &BloomStep, input: &Linear, extra: Option<&Linear>) -> Option<Linear> {
    let p = step.params.map(|row| row.map(fx_to_f32));
    let [w, h] = step.size;
    let texel = [texel(w), texel(h)];
    let transparent = Linear::transparent();
    let extra = extra.unwrap_or(&transparent);
    match step.shader {
        "builtin-bloom-down" => Some(Linear::map(w, h, |i| {
            let o = texel.map(|t| t * p[0][1]);
            let tap = |dx: f32, dy: f32| {
                let c = input.sample([i.uv[0] + dx * o[0], i.uv[1] + dy * o[1]]);
                let b = c[0].max(c[1]).max(c[2]);
                let kept = c.map(|v| v * ((b - p[0][0]).max(0.0) / b.max(0.0001)));
                if p[0][2] > 0.5 { kept } else { c }
            };
            let (a, b) = (
                add(tap(-1.0, -1.0), tap(1.0, -1.0)),
                add(tap(-1.0, 1.0), tap(1.0, 1.0)),
            );
            add(a, b).map(|v| v * 0.25)
        })),
        "builtin-bloom-up" => Some(Linear::map(w, h, |i| {
            let at =
                |dx: f32, dy: f32| input.sample([i.uv[0] + dx * texel[0], i.uv[1] + dy * texel[1]]);
            let corners = add(
                add(at(-1.0, -1.0), at(1.0, 1.0)),
                add(at(1.0, -1.0), at(-1.0, 1.0)),
            );
            let sides = add(
                add(at(-1.0, 0.0), at(1.0, 0.0)),
                add(at(0.0, -1.0), at(0.0, 1.0)),
            );
            let sum = add(
                add(corners, sides.map(|v| v * 2.0)),
                at(0.0, 0.0).map(|v| v * 4.0),
            );
            mix(extra.sample(i.uv), sum.map(|v| v / 16.0), p[0][0] / 255.0)
        })),
        "builtin-bloom-mix" => Some(Linear::map(w, h, |i| {
            let s = input.fetch(i.px[0].floor() as i32, i.px[1].floor() as i32);
            let g = extra.sample(i.uv);
            [
                s[0] + g[0] * p[0][0],
                s[1] + g[1] * p[0][0],
                s[2] + g[2] * p[0][0],
                s[3],
            ]
        })),
        _ => None,
    }
}

/// Runs a bloom chain from [`super::bloom`] on `input`, giving its output.
fn run_bloom(steps: &[BloomStep], input: Linear) -> Option<Linear> {
    let mut textures = std::collections::HashMap::from([(BloomTexture::Input, input)]);
    for step in steps {
        let extra = step.extra.and_then(|t| textures.get(&t));
        let out = bloom_step(step, textures.get(&step.input)?, extra)?;
        textures.insert(step.output, out);
    }
    textures.remove(&BloomTexture::Output)
}

fn add(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|c| a[c] + b[c])
}

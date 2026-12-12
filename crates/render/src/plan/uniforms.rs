//! The numbers a shader reads, packed on the CPU with exact bytes (render contract, Fixed rules 3 and 4).

use bytemuck::{Pod, Zeroable};
use fixed::Fx;
use game::Rgba;

/// The per-frame uniform block, `LnFrame` in WGSL: 48 bytes at group 0 binding 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct LnFrame {
    /// Seconds of drawn game time, wrapped every hour of game time.
    pub time: f32,
    /// The interpolation fraction, 1 in captures.
    pub alpha: f32,
    pub tick: u32,
    pub tick_rate: u32,
    /// Pixels of the area being drawn.
    pub resolution: [f32; 2],
    /// `1 / resolution` (0 for an empty side).
    pub texel: [f32; 2],
    /// Output pixels per virtual pixel: the output height over 720.
    pub virtual_px: f32,
    pub _pad: [f32; 3],
}

/// `raw / 65536`, computed in `f64` and narrowed once.
pub fn fx_to_f32(v: Fx) -> f32 {
    (f64::from(v.0) / 65536.0) as f32
}

/// A `u8` strength or level as `n / 255`, computed in `f64` and narrowed once.
pub fn u8_to_f32(n: u8) -> f32 {
    (f64::from(n) / 255.0) as f32
}

/// The sRGB transfer function undone for one 0..=255 channel, in `f64`.
fn linear(c: u8) -> f64 {
    let s = f64::from(c) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// `c` in linear light with its colour multiplied by its alpha, each channel computed in `f64` and narrowed once.
pub fn rgba_linear_premultiplied(c: Rgba) -> [f32; 4] {
    let a = f64::from(c.a) / 255.0;
    let rgb = [c.r, c.g, c.b].map(|v| (linear(v) * a) as f32);
    [rgb[0], rgb[1], rgb[2], a as f32]
}

/// The frame block for `tick` at interpolation fraction `alpha`, drawing an area of `area` pixels in an output
/// `out_height` pixels tall. `time` is `max(0, tick - 1 + alpha)` ticks, wrapped every `tick_rate * 3600` ticks,
/// in seconds; a tick rate of 0 gives time 0.
pub fn frame_uniforms(
    tick: u32,
    tick_rate: u32,
    alpha: f32,
    area: [u32; 2],
    out_height: u32,
) -> LnFrame {
    let virtual_px = (f64::from(out_height) / 720.0) as f32;
    frame_uniforms_px(tick, tick_rate, alpha, area, virtual_px)
}

/// `frame_uniforms` with the output pixels per virtual pixel given (E5 rule 6: the placed frame's height over the
/// screen's for a screen other than the landscape one).
pub fn frame_uniforms_px(
    tick: u32,
    tick_rate: u32,
    alpha: f32,
    area: [u32; 2],
    virtual_px: f32,
) -> LnFrame {
    let drawn = (f64::from(tick) - 1.0 + f64::from(alpha)).max(0.0);
    let period = f64::from(tick_rate) * 3600.0;
    let time = if tick_rate == 0 {
        0.0
    } else {
        drawn.rem_euclid(period) / f64::from(tick_rate)
    };
    let texel = area.map(|n| {
        if n == 0 {
            0.0
        } else {
            (1.0 / f64::from(n)) as f32
        }
    });
    LnFrame {
        time: time as f32,
        alpha,
        tick,
        tick_rate,
        resolution: area.map(|n| n as f32),
        texel,
        virtual_px,
        _pad: [0.0; 3],
    }
}

/// The sixteen material or pass parameters as `array<vec4<f32>, 4>`: row by row, little-endian.
pub fn param_block(params: &[[Fx; 4]; 4]) -> [u8; 64] {
    let mut out = [0; 64];
    let values = params.iter().flatten().map(|v| fx_to_f32(*v).to_le_bytes());
    for (chunk, bytes) in out.chunks_exact_mut(4).zip(values) {
        chunk.copy_from_slice(&bytes);
    }
    out
}

/// The frame block's bytes as the GPU reads them (little-endian).
pub fn frame_bytes(frame: &LnFrame) -> [u8; 48] {
    let mut out = [0; 48];
    let words: [u32; 12] = bytemuck::cast(*frame);
    for (chunk, w) in out.chunks_exact_mut(4).zip(words) {
        chunk.copy_from_slice(&w.to_le_bytes());
    }
    out
}

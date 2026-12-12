//! The built-in post passes (render contract, Fixed rule 11): their WGSL, written against the contract's prelude
//! ABI like a game's post shader, the parameter block each one reads, and CPU reference implementations
//! ([`reference`]) for the conformance tests. CPU only; the chain executor binds these.
//!
//! Every parameter is clamped to its documented range before it reaches a shader, so no plan value can make a
//! built-in misbehave. Sizes are in virtual pixels (1/720 of the output height).
//!
//! | Pass | Parameter | Range | Neutral |
//! | --- | --- | --- | --- |
//! | Vignette | `strength` | 0 to 255 (`n / 255` of the blend) | 0 |
//! | Vignette | `radius` | 0 to 2, the distance from the centre where darkening starts (1 at the edges' midpoints) | 2 |
//! | Vignette | `color` | any; its alpha scales the blend | alpha 0 |
//! | Pixelate | `cell` | 1 to 64 virtual pixels, rounded to whole output pixels (at least 1) | 1 at 720 |
//! | Chromatic | `offset` | -16 to 16 virtual pixels at the edges' midpoints, growing from 0 at the centre | 0 |
//! | Grade | `exposure` | -8 to 8 stops (the colour times `2^exposure`) | 0 |
//! | Grade | `contrast` | 0 to 4, around mid grey (0.18 in linear light) | 1 |
//! | Grade | `saturation` | 0 to 4, around the Rec. 709 luma | 1 |
//! | Grade | `tint` | any; multiplies the colour, its alpha scaling how much | alpha 0 or white |
//! | Lut | `strength` | 0 to 255 (`n / 255` of the mapped colour); the frame is a 256 by 16 strip of 16 slices | 0 |
//! | Crt | `curvature` | 0 to 1 (at 1 the picture's corners bend in by about half) | 0 |
//! | Crt | `scanlines` | 0 to 255, the depth of a dark line every three virtual pixels | 0 |
//! | Crt | `mask` | 0 to 255, the depth of red, green and blue stripes one virtual pixel wide (whole pixels) | 0 |
//! | Bloom | `threshold` | 0 to 255, compared in linear light with each colour's brightest channel | 255 |
//! | Bloom | `intensity` | 0 to 4, the glow's weight when added to the input | 0 |
//! | Bloom | `radius` | 0 to 255, how much each level takes from the coarser ones (0 keeps only the half or quarter size level) | any |
//! | ColorFilter | `strength` | 0 to 255 (`n / 255` of the filter, blended from the identity); see [`color`] | 0 or `Off` |
//! | Transition | `coverage` | 0 to 1 of the whole output, bars included; 0 leaves it unchanged, 1 covers it | 0 |
//! | Transition | `center` | -1280 to 2560 by -720 to 1440 virtual pixels (the iris centre) | any |

pub mod color;
pub mod reference;

use crate::plan::uniforms::rgba_linear_premultiplied;
use fixed::Fx;
use game::Rgba;
use game::render::{PostPass, Quality, ShaderSource, TextureRef, TransitionShape, WipeFrom};

/// Blends towards a colour away from the centre.
pub const VIGNETTE: ShaderSource =
    ShaderSource::post("builtin-vignette", include_str!("vignette.wgsl"));
/// Blocks of whole output pixels, each showing the input texel at its centre.
pub const PIXELATE: ShaderSource =
    ShaderSource::post("builtin-pixelate", include_str!("pixelate.wgsl"));
/// Red and blue sampled apart, further towards the edges.
pub const CHROMATIC: ShaderSource =
    ShaderSource::post("builtin-chromatic", include_str!("chromatic.wgsl"));
/// Exposure, contrast, saturation and a tint, in linear light.
pub const GRADE: ShaderSource = ShaderSource::post("builtin-grade", include_str!("grade.wgsl"));
/// Each colour mapped through a 16 by 16 by 16 colour cube in texture slot 0.
pub const LUT: ShaderSource = ShaderSource::post("builtin-lut", include_str!("lut.wgsl"));
/// Barrel distortion, scanlines and an aperture mask.
pub const CRT: ShaderSource = ShaderSource::post("builtin-crt", include_str!("crt.wgsl"));
/// Bloom's downsampling, with the threshold on the first level.
pub const BLOOM_DOWN: ShaderSource =
    ShaderSource::post("builtin-bloom-down", include_str!("bloom_down.wgsl"));

/// Bloom's upsampling, mixing each level with the one below it.
pub const BLOOM_UP: ShaderSource =
    ShaderSource::post("builtin-bloom-up", include_str!("bloom_up.wgsl"));
/// Bloom's last step, adding the glow to the input.
pub const BLOOM_MIX: ShaderSource =
    ShaderSource::post("builtin-bloom-mix", include_str!("bloom_mix.wgsl"));

/// Each colour times a 3 by 3 matrix plus an offset: every colour vision filter (Q-4). Kept out of [`SHADERS`],
/// whose length a conformance test fixes; [`ALL_SHADERS`] holds both.
pub const COLOR_MATRIX: ShaderSource =
    ShaderSource::post("builtin-color-matrix", include_str!("color_matrix.wgsl"));

/// A scene transition's cover (QW-5) over the whole output, letterbox bars included. Kept out of [`SHADERS`].
pub const TRANSITION: ShaderSource =
    ShaderSource::post("builtin-transition", include_str!("transition.wgsl"));

/// Every built-in post shader the chain can bind: [`SHADERS`], [`TRANSITION`], then [`COLOR_MATRIX`].
pub const ALL_SHADERS: &[ShaderSource] = &[
    VIGNETTE,
    PIXELATE,
    CHROMATIC,
    GRADE,
    LUT,
    CRT,
    BLOOM_DOWN,
    BLOOM_UP,
    BLOOM_MIX,
    TRANSITION,
    COLOR_MATRIX,
];

/// Every built-in post shader of R-4, in a fixed order.
pub const SHADERS: &[ShaderSource] = &[
    VIGNETTE, PIXELATE, CHROMATIC, GRADE, LUT, CRT, BLOOM_DOWN, BLOOM_UP, BLOOM_MIX,
];

/// A single-pass built-in, ready to bind: its shader and its parameter block (`ln_param(0)` to `ln_param(3)`).
#[derive(Clone, Debug, PartialEq)]
pub struct Builtin {
    pub shader: &'static str,
    pub params: [[Fx; 4]; 4],
    pub textures: [Option<TextureRef>; 2],
}

impl Builtin {
    fn new(shader: &ShaderSource, rows: &[[Fx; 4]]) -> Builtin {
        let mut params = [[Fx::ZERO; 4]; 4];
        params[..rows.len()].copy_from_slice(rows);
        Builtin {
            shader: shader.name,
            params,
            textures: [None, None],
        }
    }

    /// The transition placed on a game's screen of `size` whose frame is `frame` (`[x, y, w, h]` in the pass's
    /// pixels), E5 rule 6: row 2 is the frame, row 3 `[w, h, 0, 0]`, and the iris centre is clamped to `-w..=2w` by
    /// `-h..=2h`. Any other built-in is returned unchanged; rows 2 and 3 zero mean the landscape screen.
    pub fn on_screen(mut self, frame: [u32; 4], size: [u16; 2]) -> Builtin {
        if self.shader != TRANSITION.name {
            return self;
        }
        let int = |v: u32| Fx::from_int(i32::try_from(v.min(32767)).unwrap_or(32767));
        self.params[2] = frame.map(int);
        let [w, h] = size.map(i32::from);
        self.params[3] = [Fx::from_int(w), Fx::from_int(h), Fx::ZERO, Fx::ZERO];
        let clamp = |c: Fx, side: i32| c.clamp(Fx::from_int(-side), Fx::from_int(2 * side));
        self.params[0][2] = clamp(self.params[0][2], w);
        self.params[0][3] = clamp(self.params[0][3], h);
        self
    }
}

/// The built-in that runs `pass`, with every parameter clamped to its range. `None` for a custom pass.
pub fn builtin(pass: &PostPass) -> Option<Builtin> {
    match *pass {
        PostPass::Vignette {
            strength,
            radius,
            color,
        } => {
            let radius = radius.clamp(Fx::ZERO, Fx::from_int(2));
            let first = [
                Fx::from_int(i32::from(strength)),
                radius,
                Fx::ZERO,
                Fx::ZERO,
            ];
            Some(Builtin::new(&VIGNETTE, &[first, color_row(color)]))
        }
        PostPass::Pixelate { cell } => {
            let cell = Fx::from_int(i32::from(cell.clamp(1, 64)));
            Some(Builtin::new(
                &PIXELATE,
                &[[cell, Fx::ZERO, Fx::ZERO, Fx::ZERO]],
            ))
        }
        PostPass::Chromatic { offset } => {
            let offset = offset.clamp(Fx::from_int(-16), Fx::from_int(16));
            Some(Builtin::new(
                &CHROMATIC,
                &[[offset, Fx::ZERO, Fx::ZERO, Fx::ZERO]],
            ))
        }
        PostPass::Grade {
            exposure,
            contrast,
            saturation,
            tint,
        } => {
            let factors = [
                exposure.clamp(Fx::from_int(-8), Fx::from_int(8)),
                contrast.clamp(Fx::ZERO, Fx::from_int(4)),
                saturation.clamp(Fx::ZERO, Fx::from_int(4)),
                Fx::ZERO,
            ];
            Some(Builtin::new(&GRADE, &[factors, color_row(tint)]))
        }
        PostPass::Lut {
            lut,
            frame,
            strength,
        } => {
            let row = [
                Fx::from_int(i32::from(strength)),
                Fx::ZERO,
                Fx::ZERO,
                Fx::ZERO,
            ];
            let mut b = Builtin::new(&LUT, &[row]);
            b.textures[0] = Some(TextureRef::Sprite { sprite: lut, frame });
            Some(b)
        }
        PostPass::Crt {
            curvature,
            scanlines,
            mask,
        } => {
            let row = [
                curvature.clamp(Fx::ZERO, Fx::ONE),
                Fx::from_int(i32::from(scanlines)),
                Fx::from_int(i32::from(mask)),
                Fx::ZERO,
            ];
            Some(Builtin::new(&CRT, &[row]))
        }
        PostPass::ColorFilter { filter, strength } => {
            let rows = color::rows(filter, strength);
            Some(Builtin::new(&COLOR_MATRIX, &rows))
        }
        PostPass::Transition {
            shape,
            coverage,
            center,
            color,
        } => {
            let code = match shape {
                TransitionShape::Fade => 0,
                TransitionShape::Wipe(WipeFrom::Left) => 1,
                TransitionShape::Wipe(WipeFrom::Right) => 2,
                TransitionShape::Wipe(WipeFrom::Top) => 3,
                TransitionShape::Wipe(WipeFrom::Bottom) => 4,
                TransitionShape::Iris => 5,
            };
            let coverage = coverage.clamp(Fx::ZERO, Fx::ONE);
            let [x, y] = [(center[0], 1280), (center[1], 720)]
                .map(|(c, side)| Fx::from_int(i32::from(c).clamp(-side, 2 * side)));
            let first = [Fx::from_int(code), coverage, x, y];
            Some(Builtin::new(&TRANSITION, &[first, color_row(color)]))
        }
        _ => None,
    }
}

/// A colour as a parameter row: linear and premultiplied, each channel rounded to the nearest raw `Fx`.
pub fn color_row(c: Rgba) -> [Fx; 4] {
    rgba_linear_premultiplied(c).map(|v| Fx((f64::from(v) * 65536.0).round() as i32))
}

/// A texture in a bloom chain: the pass's input, a downsampled or upsampled level, or the pass's output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BloomTexture {
    Input,
    Down(usize),
    Up(usize),
    Output,
}

/// One shader run in a bloom chain, drawing all of `output`, which is `size` pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct BloomStep {
    pub shader: &'static str,
    pub params: [[Fx; 4]; 4],
    /// Read with `ln_source`, its uv spanning the whole texture.
    pub input: BloomTexture,
    /// Bound to texture slot 0, read with `ln_extra0`.
    pub extra: Option<BloomTexture>,
    pub output: BloomTexture,
    pub size: [u32; 2],
}

/// The bloom levels' sizes for an area: five from half size on `Full` and three from quarter size on `Reduced`
/// (Fixed rule 16), each side halved per level, rounded down and at least 1.
pub fn bloom_levels(area: [u32; 2], quality: Quality) -> Vec<[u32; 2]> {
    let (first, count) = match quality {
        Quality::Full => (1, 5),
        Quality::Reduced => (2, 3),
    };
    (first..first + count)
        .map(|k| area.map(|n| (n >> k).max(1)))
        .collect()
}

/// The steps that run a bloom over an area, in order; `None` for any other pass. Each level is downsampled from
/// the one before with taps one input texel from each output texel's centre: a quarter of an output texel on the
/// first `Reduced` level (four times smaller), half of one everywhere else. Then each level from the second
/// smallest up mixes its downsampled image with the upsampled level below it by the radius, and the last step
/// adds the result to the input by the intensity.
pub fn bloom(pass: &PostPass, area: [u32; 2], quality: Quality) -> Option<Vec<BloomStep>> {
    let PostPass::Bloom {
        threshold,
        intensity,
        radius,
    } = *pass
    else {
        return None;
    };
    let threshold = color_row(Rgba::new(threshold, threshold, threshold, 255))[0];
    let first_offset = match quality {
        Quality::Full => Fx::ratio(1, 2),
        Quality::Reduced => Fx::ratio(1, 4),
    };
    let levels = bloom_levels(area, quality);
    let n = levels.len();
    let mut steps = Vec::new();
    for (k, &size) in levels.iter().enumerate() {
        let (input, row) = match k {
            0 => (BloomTexture::Input, [threshold, first_offset, Fx::ONE]),
            _ => (
                BloomTexture::Down(k - 1),
                [Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO],
            ),
        };
        steps.push(bloom_step(
            &BLOOM_DOWN,
            row,
            input,
            None,
            BloomTexture::Down(k),
            size,
        ));
    }
    let radius = [Fx::from_int(i32::from(radius)), Fx::ZERO, Fx::ZERO];
    for k in (0..n - 1).rev() {
        let input = if k == n - 2 {
            BloomTexture::Down(n - 1)
        } else {
            BloomTexture::Up(k + 1)
        };
        let extra = Some(BloomTexture::Down(k));
        steps.push(bloom_step(
            &BLOOM_UP,
            radius,
            input,
            extra,
            BloomTexture::Up(k),
            levels[k],
        ));
    }
    let intensity = [
        intensity.clamp(Fx::ZERO, Fx::from_int(4)),
        Fx::ZERO,
        Fx::ZERO,
    ];
    let glow = Some(BloomTexture::Up(0));
    steps.push(bloom_step(
        &BLOOM_MIX,
        intensity,
        BloomTexture::Input,
        glow,
        BloomTexture::Output,
        area,
    ));
    Some(steps)
}

fn bloom_step(
    shader: &ShaderSource,
    row: [Fx; 3],
    input: BloomTexture,
    extra: Option<BloomTexture>,
    output: BloomTexture,
    size: [u32; 2],
) -> BloomStep {
    let mut params = [[Fx::ZERO; 4]; 4];
    params[0][..3].copy_from_slice(&row);
    BloomStep {
        shader: shader.name,
        params,
        input,
        extra,
        output,
        size,
    }
}

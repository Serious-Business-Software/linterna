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

pub mod reference;

use crate::plan::uniforms::rgba_linear_premultiplied;
use fixed::Fx;
use game::Rgba;
use game::render::{PostPass, ShaderSource, TextureRef};

/// Blends towards a colour away from the centre.
pub const VIGNETTE: ShaderSource =
    ShaderSource::post("builtin-vignette", include_str!("vignette.wgsl"));
/// Blocks of whole output pixels, each showing the input texel at its centre.
pub const PIXELATE: ShaderSource =
    ShaderSource::post("builtin-pixelate", include_str!("pixelate.wgsl"));
/// Red and blue sampled apart, further towards the edges.
pub const CHROMATIC: ShaderSource =
    ShaderSource::post("builtin-chromatic", include_str!("chromatic.wgsl"));

/// Every built-in post shader, in a fixed order.
pub const SHADERS: &[ShaderSource] = &[VIGNETTE, PIXELATE, CHROMATIC];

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
        _ => None,
    }
}

/// A colour as a parameter row: linear and premultiplied, each channel rounded to the nearest raw `Fx`.
pub fn color_row(c: Rgba) -> [Fx; 4] {
    rgba_linear_premultiplied(c).map(|v| Fx((f64::from(v) * 65536.0).round() as i32))
}

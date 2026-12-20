//! Integer BT.601 limited-range YCbCr to full-range RGBA8: the only colour conversion of the video crate.

use crate::plane::PlaneFrame;

/// Q16 fixed-point BT.601 coefficients for luma 16 to 235 and chroma 16 to 240.
const Y_SCALE: i32 = 76_309;
const CR_R: i32 = 104_597;
const CB_G: i32 = 25_675;
const CR_G: i32 = 53_279;
const CB_B: i32 = 132_201;
const ROUND: i32 = 1 << 15;

fn clamp(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}

/// One sample: luma `y`, chroma `cb` and `cr` centred on 128, to three full-range channels.
fn rgb(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    let luma = Y_SCALE * (i32::from(y) - 16);
    let blue = i32::from(cb) - 128;
    let red = i32::from(cr) - 128;
    [
        clamp((luma + CR_R * red + ROUND) >> 16),
        clamp((luma - CB_G * blue - CR_G * red + ROUND) >> 16),
        clamp((luma + CB_B * blue + ROUND) >> 16),
    ]
}

/// Converts a decoded picture to RGBA8, top-down with alpha 255, resizing and reusing `out`. Chroma is
/// replicated to each luma sample for 4:2:0 and 4:2:2 and used directly for 4:4:4; no float and no filtering
/// is involved.
pub fn rgba(planes: &PlaneFrame, out: &mut Vec<u8>) {
    let (w, h) = (usize::from(planes.width), usize::from(planes.height));
    let (sx, sy) = planes.chroma.subsampling();
    let cw = w.div_ceil(sx);
    out.clear();
    out.resize(w * h * 4, 0);
    for row in 0..h {
        let cy = row / sy;
        for col in 0..w {
            let cx = col / sx;
            let at = cy * cw + cx;
            let y = planes.y[row * w + col];
            let [r, g, b] = rgb(y, planes.u[at], planes.v[at]);
            let dst = (row * w + col) * 4;
            out[dst..dst + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
}

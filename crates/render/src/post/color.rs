//! The colour vision filters' matrices (Q-4). Each filter is an affine map of linear, premultiplied colour: a 3 by 3
//! matrix and an offset scaled by alpha, which `color_matrix.wgsl` applies and [`super::reference`] copies.
//!
//! Simulation uses the severity 1.0 matrices of Machado, Oliveira and Fernandes, "A Physiologically-based Model for
//! Simulation of Color Vision Deficiency", IEEE TVCG 15(6), 2009 (their table of matrices by severity), which act on
//! linear RGB.
//! Correction is daltonization after Fidaner, Lin and Ozguven, "Analysis of Color Blindness" (Stanford, 2005): the
//! error between a colour and its simulation is shifted into channels the viewer can still tell apart and added
//! back, `c + D (c - S c)`. Their shift for protanopia and deuteranopia moves the red error into green and blue; for
//! tritanopia the same idea is mirrored, moving the blue error into red and green. Neutral greys map to themselves
//! under every simulation and correction, because each simulation row sums to 1.

use fixed::Fx;
use game::render::ColorFilter;

type Mat = [[f64; 3]; 3];

const IDENTITY: Mat = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Machado et al. 2009, protanopia (severity 1.0).
pub const PROTANOPIA: Mat = [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
];

/// Machado et al. 2009, deuteranopia (severity 1.0).
pub const DEUTERANOPIA: Mat = [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.011820, 0.042940, 0.968881],
];

/// Machado et al. 2009, tritanopia (severity 1.0).
pub const TRITANOPIA: Mat = [
    [1.255528, -0.076749, -0.178779],
    [-0.078411, 0.930809, 0.147602],
    [0.004733, 0.691367, 0.303900],
];

/// Fidaner et al. 2005: the red error shifted into green and blue.
const SHIFT_RED: Mat = [[0.0, 0.0, 0.0], [0.7, 1.0, 0.0], [0.7, 0.0, 1.0]];

/// The same shift mirrored for tritanopia: the blue error shifted into red and green.
const SHIFT_BLUE: Mat = [[1.0, 0.0, 0.7], [0.0, 1.0, 0.7], [0.0, 0.0, 0.0]];

/// High contrast: contrast around mid grey (0.18 in linear light) and saturation around the Rec. 709 luma.
const CONTRAST: f64 = 1.4;
const SATURATION: f64 = 1.25;
const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

fn mul(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}

/// `c + shift (c - sim c)` as one matrix.
fn daltonize(sim: &Mat, shift: &Mat) -> Mat {
    let error: Mat = std::array::from_fn(|r| std::array::from_fn(|c| IDENTITY[r][c] - sim[r][c]));
    let moved = mul(shift, &error);
    std::array::from_fn(|r| std::array::from_fn(|c| IDENTITY[r][c] + moved[r][c]))
}

/// The filter's matrix and offset at full strength, in `f64`.
pub fn affine(filter: ColorFilter) -> (Mat, [f64; 3]) {
    let matrix = match filter {
        ColorFilter::Off => IDENTITY,
        ColorFilter::Protanopia => daltonize(&PROTANOPIA, &SHIFT_RED),
        ColorFilter::Deuteranopia => daltonize(&DEUTERANOPIA, &SHIFT_RED),
        ColorFilter::Tritanopia => daltonize(&TRITANOPIA, &SHIFT_BLUE),
        ColorFilter::SimulateProtanopia => PROTANOPIA,
        ColorFilter::SimulateDeuteranopia => DEUTERANOPIA,
        ColorFilter::SimulateTritanopia => TRITANOPIA,
        ColorFilter::HighContrast => std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                let sat = LUMA[c] * (1.0 - SATURATION) + IDENTITY[r][c] * SATURATION;
                sat * CONTRAST
            })
        }),
    };
    let offset = match filter {
        ColorFilter::HighContrast => [0.18 * (1.0 - CONTRAST); 3],
        _ => [0.0; 3],
    };
    (matrix, offset)
}

/// The parameter rows of `filter` at `strength` (0 to 255): rows 0 to 2 are the matrix rows with the offset in `w`,
/// blended from the identity by `strength / 255` in `f64` and rounded to the nearest raw `Fx`; row 3 is zero.
pub fn rows(filter: ColorFilter, strength: u8) -> [[Fx; 4]; 4] {
    let (matrix, offset) = affine(filter);
    let t = f64::from(strength) / 255.0;
    let fx = |v: f64| Fx((v * 65536.0).round() as i32);
    std::array::from_fn(|r| {
        std::array::from_fn(|c| match (r, c) {
            (3, _) => Fx::ZERO,
            (_, 3) => fx(offset[r] * t),
            _ => fx(IDENTITY[r][c] + (matrix[r][c] - IDENTITY[r][c]) * t),
        })
    })
}

//! Q-4: the colour vision filters' matrices. The simulations are Machado et al.'s published severity 1.0 matrices,
//! every filter keeps neutral greys (high contrast only spreads them around mid grey), strength blends from the
//! identity, and the correction makes red and green, which a protanope's simulation brings together, differ again.

use fixed::Fx;
use game::render::{ColorFilter, PostPass};
use render::post::color::{PROTANOPIA, affine, rows};
use render::post::{ALL_SHADERS, COLOR_MATRIX, SHADERS, builtin};

fn apply(filter: ColorFilter, c: [f64; 3]) -> [f64; 3] {
    let (m, o) = affine(filter);
    std::array::from_fn(|r| (0..3).map(|k| m[r][k] * c[k]).sum::<f64>() + o[r])
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

#[test]
fn simulations_use_the_published_matrices_and_rows_sum_to_one() {
    assert_eq!(PROTANOPIA[0], [0.152286, 1.052583, -0.204868]);
    for f in [
        ColorFilter::SimulateProtanopia,
        ColorFilter::SimulateDeuteranopia,
        ColorFilter::SimulateTritanopia,
    ] {
        for row in affine(f).0 {
            assert!((row.iter().sum::<f64>() - 1.0).abs() < 1e-5, "{f:?}");
        }
    }
}

#[test]
fn greys_stay_grey_and_high_contrast_spreads_them() {
    for f in ColorFilter::ALL {
        for v in [0.0, 0.05, 0.18, 0.5, 1.0] {
            let out = apply(f, [v; 3]);
            if f == ColorFilter::HighContrast {
                let want = (v - 0.18) * 1.4 + 0.18;
                assert!(out.iter().all(|c| (c - want).abs() < 1e-9), "{f:?} {v}");
            } else {
                assert!(
                    out.iter().all(|c| (c - v).abs() < 1e-5),
                    "{f:?} {v}: {out:?}"
                );
            }
        }
    }
}

#[test]
fn correction_separates_what_the_deficiency_merges() {
    let (red, green) = ([0.8, 0.1, 0.05], [0.1, 0.6, 0.05]);
    let seen = |f, c| apply(ColorFilter::SimulateProtanopia, apply(f, c));
    let plain = distance(seen(ColorFilter::Off, red), seen(ColorFilter::Off, green));
    let fixed = distance(
        seen(ColorFilter::Protanopia, red),
        seen(ColorFilter::Protanopia, green),
    );
    assert!(fixed > plain * 1.2, "{plain} to {fixed}");
}

#[test]
fn strength_blends_from_the_identity_and_the_pass_binds_the_matrix() {
    let identity = rows(ColorFilter::Off, 255);
    assert_eq!(rows(ColorFilter::Deuteranopia, 0), identity);
    assert_eq!(identity[0], [Fx::ONE, Fx::ZERO, Fx::ZERO, Fx::ZERO]);
    assert_eq!(identity[3], [Fx::ZERO; 4]);
    let full = rows(ColorFilter::SimulateProtanopia, 255);
    assert_eq!(full[0][1], Fx((1.052583f64 * 65536.0).round() as i32));
    let half = rows(ColorFilter::HighContrast, 51);
    assert_eq!(
        half[0][3],
        Fx((0.18 * -0.4 * 0.2f64 * 65536.0).round() as i32)
    );
    let pass = PostPass::ColorFilter {
        filter: ColorFilter::Tritanopia,
        strength: 200,
    };
    let b = builtin(&pass).expect("a built-in");
    assert_eq!(b.shader, COLOR_MATRIX.name);
    assert_eq!(b.params, rows(ColorFilter::Tritanopia, 200));
    assert_eq!(&ALL_SHADERS[..SHADERS.len()], SHADERS);
    assert_eq!(ALL_SHADERS.last(), Some(&COLOR_MATRIX));
}

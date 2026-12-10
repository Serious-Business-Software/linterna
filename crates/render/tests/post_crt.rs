//! The CRT built-in: curvature clamped to 0..=1, its WGSL registered, and a CPU reference with barrel distortion,
//! scanlines every three virtual pixels and an aperture mask. Expected bytes were computed independently in `f64`
//! from the formula in `crt.wgsl`.

use fixed::Fx;
use game::render::{PostPass, ShaderKind};
use render::post::reference::{Context, apply};
use render::post::{SHADERS, builtin};
use render::readback::RgbaImage;

/// 64 by 36: red rises with x, blue falls with x and green rises with y.
fn ramp() -> RgbaImage {
    let pixels =
        (0..36u8).flat_map(|y| (0..64u8).flat_map(move |x| [x * 4, y * 7, 255 - x * 4, 255]));
    RgbaImage {
        width: 64,
        height: 36,
        pixels: pixels.collect(),
    }
}

fn crt(curvature: Fx, scanlines: u8, mask: u8) -> PostPass {
    PostPass::Crt {
        curvature,
        scanlines,
        mask,
    }
}

#[test]
fn curvature_is_clamped_and_the_shader_registered() {
    for (curvature, sent) in [
        (Fx::from_int(3), Fx::ONE),
        (Fx::from_int(-1), Fx::ZERO),
        (Fx::ratio(1, 4), Fx::ratio(1, 4)),
    ] {
        let b = builtin(&crt(curvature, 96, 255)).unwrap();
        assert_eq!(b.shader, "builtin-crt");
        assert_eq!(
            b.params[0],
            [sent, Fx::from_int(96), Fx::from_int(255), Fx::ZERO]
        );
        assert_eq!(b.params[1..], [[Fx::ZERO; 4]; 3]);
    }
    let s = SHADERS.iter().find(|s| s.name == "builtin-crt").unwrap();
    assert_eq!(s.kind, ShaderKind::Post);
    assert!(s.wgsl.contains("fn post(i: LnPostIn) -> vec4<f32>"));
}

#[test]
fn a_flat_screen_without_lines_or_mask_is_the_identity() {
    let image = ramp();
    assert_eq!(
        apply(&crt(Fx::ZERO, 0, 0), &image, &Context::new(1.0)).unwrap(),
        image
    );
}

#[test]
fn curvature_bends_the_picture_and_blacks_out_the_rest() {
    let out = apply(&crt(Fx::ONE, 0, 0), &ramp(), &Context::new(1.0)).unwrap();
    assert_eq!(out.pixel(16, 9), [57, 56, 198, 255]);
    assert_eq!(out.pixel(32, 18), [128, 126, 127, 255]);
    assert_eq!(out.pixel(40, 25), [162, 178, 93, 255]);
    for (x, y) in [(0, 0), (63, 18), (32, 0), (63, 35)] {
        assert_eq!(out.pixel(x, y), [0, 0, 0, 255], "({x}, {y})");
    }
    let out = apply(&crt(Fx::ratio(1, 2), 200, 100), &ramp(), &Context::new(1.0)).unwrap();
    assert_eq!(out.pixel(32, 18), [91, 90, 115, 255]);
    assert_eq!(out.pixel(40, 25), [67, 95, 36, 255]);
}

#[test]
fn scanlines_repeat_every_three_virtual_pixels() {
    let grey = RgbaImage {
        width: 12,
        height: 12,
        pixels: [128, 128, 128, 255].repeat(144),
    };
    // At full strength the line centres (1.5 virtual pixels into each period) are black and the rest is at 0.75.
    let out = apply(&crt(Fx::ZERO, 255, 0), &grey, &Context::new(1.0)).unwrap();
    for y in 0..12 {
        let want = if y % 3 == 1 { 0 } else { 112 };
        assert_eq!(out.pixel(5, y), [want, want, want, 255], "row {y}");
    }
    // At two output pixels per virtual pixel the period is six rows.
    let out = apply(&crt(Fx::ZERO, 255, 0), &grey, &Context::new(2.0)).unwrap();
    let rows: Vec<u8> = (0..12).map(|y| out.pixel(0, y)[0]).collect();
    assert_eq!(rows, [124, 92, 32, 32, 92, 124].repeat(2));
}

#[test]
fn the_mask_keeps_one_channel_per_stripe() {
    let out = apply(&crt(Fx::ZERO, 128, 255), &ramp(), &Context::new(2.0)).unwrap();
    assert_eq!(out.pixel(16, 9), [0, 0, 144, 255]);
    assert_eq!(out.pixel(32, 18), [0, 124, 0, 255]);
    assert_eq!(out.pixel(40, 25), [0, 0, 83, 255]);
    assert_eq!(out.pixel(63, 18), [0, 124, 0, 255]);
    // At one output pixel per virtual pixel the stripes are one pixel wide.
    let image = RgbaImage {
        width: 6,
        height: 1,
        pixels: [200, 200, 200, 255].repeat(6),
    };
    let out = apply(&crt(Fx::ZERO, 0, 255), &image, &Context::new(1.0)).unwrap();
    let channels: Vec<[u8; 3]> = (0..6)
        .map(|x| out.pixel(x, 0))
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    let stripes = [[200, 0, 0], [0, 200, 0], [0, 0, 200]];
    assert_eq!(channels, [stripes, stripes].concat());
}

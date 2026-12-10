//! The chromatic aberration built-in: its offset is clamped to -16..=16 virtual pixels, its WGSL is registered,
//! and its CPU reference samples red outwards and blue inwards with bilinear filtering in linear light. Expected
//! bytes were computed independently in `f64` from the formula in `chromatic.wgsl`.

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

fn chromatic(offset: Fx) -> PostPass {
    PostPass::Chromatic { offset }
}

#[test]
fn the_offset_is_clamped_and_the_shader_registered() {
    for (offset, sent) in [
        (Fx::from_int(100), 16),
        (Fx::from_int(-100), -16),
        (Fx::from_int(3), 3),
    ] {
        let b = builtin(&chromatic(offset)).unwrap();
        assert_eq!(b.shader, "builtin-chromatic");
        assert_eq!(
            b.params[0],
            [Fx::from_int(sent), Fx::ZERO, Fx::ZERO, Fx::ZERO]
        );
        assert_eq!(b.params[1..], [[Fx::ZERO; 4]; 3]);
    }
    let s = SHADERS
        .iter()
        .find(|s| s.name == "builtin-chromatic")
        .unwrap();
    assert_eq!(s.kind, ShaderKind::Post);
    assert!(s.wgsl.contains("fn post(i: LnPostIn) -> vec4<f32>"));
}

#[test]
fn red_and_blue_sample_apart_towards_the_edges() {
    let image = ramp();
    let out = apply(&chromatic(Fx::from_int(3)), &image, &Context::new(1.0)).unwrap();
    let expected = [
        ((0, 0), [0, 243]),
        ((10, 5), [32, 207]),
        ((32, 18), [128, 127]),
        ((50, 20), [207, 62]),
        ((63, 35), [252, 15]),
    ];
    for ((x, y), [r, b]) in expected {
        let src = image.pixel(x, y);
        assert_eq!(out.pixel(x, y), [r, src[1], b, src[3]], "({x}, {y})");
    }
    // Sizes are in virtual pixels, and a negative offset swaps the directions.
    let out = apply(&chromatic(Fx::from_int(-5)), &image, &Context::new(1.5)).unwrap();
    let expected = [
        ((0, 0), [30, 255]),
        ((10, 5), [60, 235]),
        ((50, 20), [183, 38]),
        ((63, 35), [222, 3]),
    ];
    for ((x, y), [r, b]) in expected {
        let src = image.pixel(x, y);
        assert_eq!(out.pixel(x, y), [r, src[1], b, src[3]], "({x}, {y})");
    }
}

#[test]
fn green_and_alpha_never_move_and_a_zero_offset_is_the_identity() {
    let image = ramp();
    assert_eq!(
        apply(&chromatic(Fx::ZERO), &image, &Context::new(1.0)).unwrap(),
        image
    );
    // With red equal to blue, the red of one offset is the blue of its negation.
    let mut mirrored = image.clone();
    for p in mirrored.pixels.chunks_exact_mut(4) {
        p[2] = p[0];
        p[3] = 200;
    }
    let cx = Context::new(1.0);
    let plus = apply(&chromatic(Fx::from_int(7)), &mirrored, &cx).unwrap();
    let minus = apply(&chromatic(Fx::from_int(-7)), &mirrored, &cx).unwrap();
    for (i, (p, m)) in plus
        .pixels
        .chunks_exact(4)
        .zip(minus.pixels.chunks_exact(4))
        .enumerate()
    {
        let src = &mirrored.pixels[i * 4..i * 4 + 4];
        assert_eq!([p[1], p[3]], [src[1], src[3]], "pixel {i}");
        assert_eq!((p[0], p[2]), (m[2], m[0]), "pixel {i}");
    }
}

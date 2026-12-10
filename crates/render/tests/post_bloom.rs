//! The whole bloom chain: downsampling, upsampling by the radius and the final mix by the intensity, on both
//! quality tiers. Expected bytes for uniform images were computed independently in `f64`: every level of a
//! uniform image holds its thresholded colour, so the output is the input plus that colour times the intensity.

use fixed::Fx;
use game::render::{PostPass, Quality, ShaderKind};
use render::post::reference::{Context, apply};
use render::post::{BloomTexture, SHADERS, bloom};
use render::readback::RgbaImage;

fn pass(threshold: u8, intensity: Fx, radius: u8) -> PostPass {
    PostPass::Bloom {
        threshold,
        intensity,
        radius,
    }
}

fn filled(width: u32, height: u32, c: [u8; 4]) -> RgbaImage {
    RgbaImage {
        width,
        height,
        pixels: c.repeat((width * height) as usize),
    }
}

/// Black, with one white texel at (32, 18).
fn dot() -> RgbaImage {
    let mut image = filled(64, 36, [0, 0, 0, 255]);
    let i = (18 * 64 + 32) * 4;
    image.pixels[i..i + 3].copy_from_slice(&[255, 255, 255]);
    image
}

#[test]
fn levels_are_upsampled_from_the_smallest_and_mixed_into_the_input() {
    let steps = bloom(&pass(200, Fx::from_int(9), 128), [64, 36], Quality::Full).unwrap();
    let rest: Vec<_> = steps
        .iter()
        .skip_while(|s| s.shader == "builtin-bloom-down")
        .collect();
    assert_eq!(steps.len() - rest.len(), 5);
    let ups: Vec<_> = rest
        .iter()
        .take(4)
        .map(|s| (s.shader, s.input, s.extra, s.output, s.size))
        .collect();
    let up = "builtin-bloom-up";
    let expected = [
        (
            up,
            BloomTexture::Down(4),
            Some(BloomTexture::Down(3)),
            BloomTexture::Up(3),
            [4, 2],
        ),
        (
            up,
            BloomTexture::Up(3),
            Some(BloomTexture::Down(2)),
            BloomTexture::Up(2),
            [8, 4],
        ),
        (
            up,
            BloomTexture::Up(2),
            Some(BloomTexture::Down(1)),
            BloomTexture::Up(1),
            [16, 9],
        ),
        (
            up,
            BloomTexture::Up(1),
            Some(BloomTexture::Down(0)),
            BloomTexture::Up(0),
            [32, 18],
        ),
    ];
    assert_eq!(ups, expected);
    assert!(
        rest[..4]
            .iter()
            .all(|s| s.params[0] == [Fx::from_int(128), Fx::ZERO, Fx::ZERO, Fx::ZERO])
    );
    let last = rest[4];
    assert_eq!(rest.len(), 5);
    assert_eq!(
        (last.shader, last.input, last.extra, last.output),
        (
            "builtin-bloom-mix",
            BloomTexture::Input,
            Some(BloomTexture::Up(0)),
            BloomTexture::Output
        )
    );
    assert_eq!(last.size, [64, 36]);
    // The intensity is clamped to 0..=4.
    assert_eq!(
        last.params[0],
        [Fx::from_int(4), Fx::ZERO, Fx::ZERO, Fx::ZERO]
    );
    let steps = bloom(&pass(200, Fx::from_int(-1), 0), [64, 36], Quality::Reduced).unwrap();
    assert_eq!(steps.len(), 3 + 2 + 1);
    assert_eq!(steps[5].params[0][0], Fx::ZERO);
    for name in ["builtin-bloom-up", "builtin-bloom-mix"] {
        let s = SHADERS.iter().find(|s| s.name == name).unwrap();
        assert_eq!(s.kind, ShaderKind::Post);
        assert!(
            s.wgsl.contains("fn post(i: LnPostIn) -> vec4<f32>"),
            "{name}"
        );
    }
}

#[test]
fn no_intensity_or_nothing_above_the_threshold_is_the_identity() {
    let image = dot();
    let cx = Context::new(1.0);
    assert_eq!(apply(&pass(0, Fx::ZERO, 128), &image, &cx).unwrap(), image);
    assert_eq!(
        apply(&pass(255, Fx::from_int(4), 128), &image, &cx).unwrap(),
        image
    );
}

#[test]
fn a_uniform_image_gains_its_thresholded_colour() {
    for quality in [Quality::Full, Quality::Reduced] {
        let cx = Context::new(1.0).quality(quality);
        let grey = filled(64, 36, [150, 150, 150, 255]);
        let out = apply(&pass(100, Fx::ratio(1, 2), 128), &grey, &cx).unwrap();
        assert_eq!(out, filled(64, 36, [168, 168, 168, 255]), "{quality:?}");
        let out = apply(&pass(100, Fx::from_int(2), 255), &grey, &cx).unwrap();
        assert_eq!(out, filled(64, 36, [212, 212, 212, 255]), "{quality:?}");
        let orange = filled(64, 36, [200, 80, 40, 128]);
        let out = apply(&pass(60, Fx::ONE, 0), &orange, &cx).unwrap();
        assert_eq!(out, filled(64, 36, [255, 109, 57, 128]), "{quality:?}");
    }
}

#[test]
fn the_radius_widens_the_glow_and_the_tier_changes_it() {
    let image = dot();
    let glow = |radius, quality| {
        let cx = Context::new(1.0).quality(quality);
        apply(&pass(0, Fx::ONE, radius), &image, &cx).unwrap()
    };
    let tight = glow(0, Quality::Full);
    let wide = glow(255, Quality::Full);
    // With radius 0 only the half size level glows, a few pixels around the dot.
    assert_eq!(tight.pixel(32, 18), [255, 255, 255, 255]);
    assert!(tight.pixel(34, 18)[0] > 0);
    assert_eq!(tight.pixel(44, 18), [0, 0, 0, 255]);
    assert!(wide.pixel(44, 18)[0] > 0, "{:?}", wide.pixel(44, 18));
    let reduced = glow(255, Quality::Reduced);
    assert_ne!(reduced, wide);
    assert!(reduced.pixel(36, 18)[0] > 0);
    // Alpha is never changed.
    assert!(wide.pixels.chunks_exact(4).all(|p| p[3] == 255));
}

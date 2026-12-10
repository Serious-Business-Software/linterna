//! The vignette and pixelate built-ins: their parameters are clamped to the documented ranges, their WGSL is
//! registered as post shaders, and their CPU references give the expected pixels. Expected vignette bytes were
//! computed independently in `f64` from the formula in `vignette.wgsl`.

use fixed::Fx;
use game::Rgba;
use game::render::{PostPass, ShaderKind};
use render::post::reference::{Context, Linear, apply};
use render::post::{SHADERS, builtin, color_row};
use render::readback::RgbaImage;

fn uniform(width: u32, height: u32, value: [u8; 4]) -> RgbaImage {
    let pixels = (0..width * height).flat_map(|_| value).collect();
    RgbaImage {
        width,
        height,
        pixels,
    }
}

/// Red rises with x and green with y, so every pixel of an 8 by 8 image is distinct.
fn ramp() -> RgbaImage {
    let pixels = (0..8u8).flat_map(|y| (0..8u8).flat_map(move |x| [x * 30, y * 30, 7, 255]));
    RgbaImage {
        width: 8,
        height: 8,
        pixels: pixels.collect(),
    }
}

fn vignette(strength: u8, radius: Fx, color: Rgba) -> PostPass {
    PostPass::Vignette {
        strength,
        radius,
        color,
    }
}

#[test]
fn parameters_are_clamped_to_their_ranges() {
    let red = Rgba::new(255, 0, 0, 255);
    let b = builtin(&vignette(200, Fx::from_int(5), red)).unwrap();
    assert_eq!(b.shader, "builtin-vignette");
    assert_eq!(
        b.params[0],
        [Fx::from_int(200), Fx::from_int(2), Fx::ZERO, Fx::ZERO]
    );
    assert_eq!(b.params[1], [Fx::ONE, Fx::ZERO, Fx::ZERO, Fx::ONE]);
    assert_eq!(b.params[2..], [[Fx::ZERO; 4]; 2]);
    assert_eq!(b.textures, [None, None]);
    let b = builtin(&vignette(1, Fx::from_int(-1), red)).unwrap();
    assert_eq!(b.params[0][..2], [Fx::from_int(1), Fx::ZERO]);
    // Half-transparent white is premultiplied: 0.5 in every channel.
    let half = Fx(32897);
    assert_eq!(color_row(Rgba::new(255, 255, 255, 128)), [half; 4]);
    for (cell, sent) in [(0, 1), (1, 1), (7, 7), (64, 64), (200, 64)] {
        let b = builtin(&PostPass::Pixelate { cell }).unwrap();
        assert_eq!(b.shader, "builtin-pixelate");
        assert_eq!(
            b.params[0],
            [Fx::from_int(sent), Fx::ZERO, Fx::ZERO, Fx::ZERO]
        );
    }
    let custom = PostPass::Custom {
        shader: "x",
        params: [[Fx::ZERO; 4]; 4],
        textures: [None, None],
    };
    assert_eq!(builtin(&custom), None);
    assert_eq!(apply(&custom, &ramp(), &Context::new(1.0)), None);
}

#[test]
fn the_shaders_are_post_shaders_with_the_required_function() {
    let names: Vec<_> = SHADERS.iter().map(|s| s.name).collect();
    assert!(
        names.contains(&"builtin-vignette") && names.contains(&"builtin-pixelate"),
        "{names:?}"
    );
    for s in SHADERS {
        assert_eq!(s.kind, ShaderKind::Post, "{}", s.name);
        assert!(
            s.wgsl.contains("fn post(i: LnPostIn) -> vec4<f32>"),
            "{}",
            s.name
        );
    }
}

#[test]
fn every_byte_survives_decoding_and_encoding() {
    let pixels: Vec<u8> = (0..=255u8).flat_map(|v| [v, v, v, v]).collect();
    let image = RgbaImage {
        width: 256,
        height: 1,
        pixels,
    };
    assert_eq!(Linear::decode(&image).encode(), image);
}

#[test]
fn vignette_darkens_towards_the_corners() {
    let grey = uniform(64, 36, [128, 128, 128, 255]);
    let cx = Context::new(0.05);
    let black = Rgba::new(0, 0, 0, 255);
    let out = apply(&vignette(255, Fx::ONE, black), &grey, &cx).unwrap();
    assert_eq!(out.pixel(0, 0), [48, 48, 48, 255]);
    assert_eq!(out.pixel(63, 35), [48, 48, 48, 255]);
    for (x, y) in [(10, 5), (20, 30), (63, 18), (32, 18)] {
        assert_eq!(out.pixel(x, y), [128, 128, 128, 255], "({x}, {y})");
    }
    let orange = Rgba::new(255, 128, 0, 255);
    let out = apply(
        &vignette(128, Fx::ratio(1, 2), orange),
        &uniform(64, 36, [60, 60, 60, 255]),
        &cx,
    )
    .unwrap();
    let expected = [
        ((0, 0), [192, 101, 41, 255]),
        ((10, 5), [191, 101, 42, 255]),
        ((20, 30), [156, 87, 50, 255]),
        ((63, 18), [191, 101, 41, 255]),
        ((5, 18), [168, 92, 47, 255]),
    ];
    for ((x, y), want) in expected {
        assert_eq!(out.pixel(x, y), want, "({x}, {y})");
    }
}

#[test]
fn a_neutral_vignette_leaves_every_byte() {
    let image = ramp();
    let cx = Context::new(1.0);
    let white = Rgba::new(255, 255, 255, 255);
    for pass in [
        vignette(0, Fx::ZERO, white),
        vignette(255, Fx::from_int(2), white),
        vignette(255, Fx::ZERO, Rgba::new(255, 255, 255, 0)),
    ] {
        assert_eq!(apply(&pass, &image, &cx).unwrap(), image, "{pass:?}");
    }
}

#[test]
fn pixelate_shows_the_centre_texel_of_each_block() {
    let image = ramp();
    let pixelate = |cell, virtual_px| {
        apply(
            &PostPass::Pixelate { cell },
            &image,
            &Context::new(virtual_px),
        )
        .unwrap()
    };
    assert_eq!(pixelate(1, 1.0), image);
    // Under half an output pixel rounds to a block of one.
    assert_eq!(pixelate(8, 0.05), image);
    let four = pixelate(4, 1.0);
    for y in 0..8 {
        for x in 0..8 {
            assert_eq!(
                four.pixel(x, y),
                image.pixel(x / 4 * 4 + 2, y / 4 * 4 + 2),
                "({x}, {y})"
            );
        }
    }
    // Sizes are in virtual pixels, and 2.5 output pixels round to even.
    assert_eq!(pixelate(8, 0.5), four);
    assert_eq!(pixelate(5, 0.5), pixelate(2, 1.0));
    // The last block's centre lies outside the image and clamps to its edge.
    let six = pixelate(6, 1.0);
    assert_eq!(six.pixel(7, 7), image.pixel(7, 7));
    assert_eq!(six.pixel(0, 0), image.pixel(3, 3));
}

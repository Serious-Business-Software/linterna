//! The grade and LUT built-ins: parameters clamped to their documented ranges, the LUT's sprite frame bound to
//! texture slot 0, and CPU references that give the expected pixels. Expected bytes were computed independently
//! in `f64` from the formulas in `grade.wgsl` and `lut.wgsl`.

use fixed::Fx;
use game::render::{PostPass, ShaderKind, TextureRef};
use game::{Atlas, AtlasSprite, Rgba, SpriteId};
use render::post::reference::{Context, apply};
use render::post::{SHADERS, builtin, color_row};
use render::readback::RgbaImage;

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[AtlasSprite::new("lut", 0, 2)],
};

fn image(colors: &[[u8; 3]]) -> RgbaImage {
    let pixels = colors.iter().flat_map(|c| [c[0], c[1], c[2], 255]);
    RgbaImage {
        width: colors.len() as u32,
        height: 1,
        pixels: pixels.collect(),
    }
}

fn rgb(image: &RgbaImage, x: u32) -> [u8; 3] {
    let p = image.pixel(x, 0);
    [p[0], p[1], p[2]]
}

fn grade(exposure: Fx, contrast: Fx, saturation: Fx, tint: Rgba) -> PostPass {
    PostPass::Grade {
        exposure,
        contrast,
        saturation,
        tint,
    }
}

const CLEAR: Rgba = Rgba::new(255, 255, 255, 0);

/// The identity cube, or its inverse: slice `x / 16` is blue, `x % 16` red and `y` green, each in steps of 17.
fn cube(invert: bool) -> RgbaImage {
    let pixels = (0..16u8).flat_map(|y| {
        (0..=255u8).flat_map(move |x| {
            let c =
                [(x % 16) * 17, y * 17, (x / 16) * 17].map(|v| if invert { 255 - v } else { v });
            [c[0], c[1], c[2], 255]
        })
    });
    RgbaImage {
        width: 256,
        height: 16,
        pixels: pixels.collect(),
    }
}

fn lut(strength: u8) -> PostPass {
    PostPass::Lut {
        lut: SpriteId::new(&ATLAS, 0),
        frame: 1,
        strength,
    }
}

#[test]
fn parameters_are_clamped_and_the_lut_frame_is_bound() {
    let b = builtin(&grade(
        Fx::from_int(-20),
        Fx::from_int(9),
        Fx::from_int(-1),
        Rgba::new(255, 0, 0, 255),
    ))
    .unwrap();
    assert_eq!(b.shader, "builtin-grade");
    assert_eq!(
        b.params[0],
        [Fx::from_int(-8), Fx::from_int(4), Fx::ZERO, Fx::ZERO]
    );
    assert_eq!(b.params[1], color_row(Rgba::new(255, 0, 0, 255)));
    assert_eq!(b.textures, [None, None]);
    let b = builtin(&grade(Fx::from_int(20), Fx::ONE, Fx::from_int(9), CLEAR)).unwrap();
    assert_eq!(
        b.params[0][..3],
        [Fx::from_int(8), Fx::ONE, Fx::from_int(4)]
    );
    let b = builtin(&lut(200)).unwrap();
    assert_eq!(b.shader, "builtin-lut");
    assert_eq!(
        b.params[0],
        [Fx::from_int(200), Fx::ZERO, Fx::ZERO, Fx::ZERO]
    );
    let sprite = SpriteId::new(&ATLAS, 0);
    assert_eq!(
        b.textures,
        [Some(TextureRef::Sprite { sprite, frame: 1 }), None]
    );
    for name in ["builtin-grade", "builtin-lut"] {
        let s = SHADERS.iter().find(|s| s.name == name).unwrap();
        assert_eq!(s.kind, ShaderKind::Post);
        assert!(
            s.wgsl.contains("fn post(i: LnPostIn) -> vec4<f32>"),
            "{name}"
        );
    }
}

#[test]
fn grade_applies_exposure_contrast_saturation_and_tint() {
    let cx = Context::new(1.0);
    let half = Fx::ratio(1, 2);
    let run = |pass: PostPass, colors: &[[u8; 3]]| apply(&pass, &image(colors), &cx).unwrap();
    let grey = [[100, 100, 100]];
    assert_eq!(
        rgb(&run(grade(Fx::ONE, Fx::ONE, Fx::ONE, CLEAR), &grey), 0),
        [138; 3]
    );
    assert_eq!(
        rgb(
            &run(grade(Fx::from_int(-2), Fx::ONE, Fx::ONE, CLEAR), &grey),
            0
        ),
        [50; 3]
    );
    let green = [[30, 200, 90]];
    assert_eq!(
        rgb(&run(grade(Fx::ZERO, Fx::ZERO, Fx::ONE, CLEAR), &green), 0),
        [118; 3]
    );
    assert_eq!(
        rgb(
            &run(grade(Fx::ZERO, Fx::from_int(2), Fx::ONE, CLEAR), &green),
            0
        ),
        [0, 252, 43]
    );
    let red = [[255, 0, 0]];
    assert_eq!(
        rgb(&run(grade(Fx::ZERO, Fx::ONE, Fx::ZERO, CLEAR), &red), 0),
        [127; 3]
    );
    let orange = [[200, 120, 40]];
    assert_eq!(
        rgb(
            &run(grade(Fx::ZERO, Fx::ONE, Fx::from_int(2), CLEAR), &orange),
            0
        ),
        [243, 96, 0]
    );
    let tint = |c| grade(Fx::ZERO, Fx::ONE, Fx::ONE, c);
    assert_eq!(
        rgb(&run(tint(Rgba::new(255, 0, 0, 255)), &orange), 0),
        [200, 0, 0]
    );
    assert_eq!(
        rgb(&run(tint(Rgba::new(255, 64, 0, 128)), &orange), 0),
        [200, 88, 26]
    );
    let all = grade(half, Fx::ratio(3, 2), half, Rgba::new(255, 200, 150, 255));
    assert_eq!(rgb(&run(all, &orange), 0), [231, 130, 75]);
}

#[test]
fn a_neutral_grade_leaves_every_byte() {
    let colors: Vec<[u8; 3]> = (0..=255u8).map(|v| [v, 255 - v, v / 2]).collect();
    let input = image(&colors);
    let cx = Context::new(1.0);
    for tint in [CLEAR, Rgba::new(255, 255, 255, 255)] {
        assert_eq!(
            apply(&grade(Fx::ZERO, Fx::ONE, Fx::ONE, tint), &input, &cx).unwrap(),
            input
        );
    }
}

#[test]
fn the_lut_maps_colours_through_its_cube() {
    let inverse = cube(true);
    let cx = Context::new(1.0).extra(0, &inverse);
    let colors = [[34, 170, 255], [100, 50, 200]];
    let input = image(&colors);
    let out = apply(&lut(255), &input, &cx).unwrap();
    assert_eq!(rgb(&out, 0), [221, 85, 0]);
    assert_eq!(rgb(&out, 1), [155, 205, 56]);
    let out = apply(&lut(128), &input, &cx).unwrap();
    assert_eq!(rgb(&out, 0), [164, 136, 187]);
    assert_eq!(apply(&lut(0), &input, &cx).unwrap(), input);
    // An unbound slot samples as transparent, so a full-strength LUT without its frame gives black.
    let out = apply(&lut(255), &input, &Context::new(1.0)).unwrap();
    assert_eq!(out.pixel(0, 0), [0, 0, 0, 255]);
}

#[test]
fn the_identity_cube_is_exact_on_its_grid_and_near_between() {
    let identity = cube(false);
    let cx = Context::new(1.0).extra(0, &identity);
    let grid: Vec<[u8; 3]> = (0..16u8)
        .flat_map(|r| (0..16u8).map(move |b| [r * 17, (15 - r) * 17, b * 17]))
        .collect();
    let input = image(&grid);
    assert_eq!(apply(&lut(255), &input, &cx).unwrap(), input);
    let between: Vec<[u8; 3]> = (0..=255u8)
        .map(|v| [v, v.wrapping_mul(7), v.wrapping_mul(13)])
        .collect();
    let input = image(&between);
    let out = apply(&lut(255), &input, &cx).unwrap();
    for (x, c) in between.iter().enumerate() {
        let got = rgb(&out, x as u32);
        for k in 0..3 {
            assert!(got[k].abs_diff(c[k]) <= 2, "{c:?} gave {got:?}");
        }
    }
}

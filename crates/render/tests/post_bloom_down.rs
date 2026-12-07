//! Bloom's levels and its downsampling steps: five levels from half size on Full and three from quarter size on
//! Reduced, the threshold applied on the first level only, and each level averaging the input it covers.

use fixed::Fx;
use game::Rgba;
use game::render::{PostPass, Quality, ShaderKind};
use render::post::reference::{Linear, bloom_step};
use render::post::{BloomStep, BloomTexture, SHADERS, bloom, bloom_levels, color_row};

fn pass(threshold: u8) -> PostPass {
    PostPass::Bloom {
        threshold,
        intensity: Fx::ONE,
        radius: 128,
    }
}

fn downs(threshold: u8, area: [u32; 2], quality: Quality) -> Vec<BloomStep> {
    let steps = bloom(&pass(threshold), area, quality).unwrap();
    steps
        .into_iter()
        .filter(|s| s.shader == "builtin-bloom-down")
        .collect()
}

fn filled(width: u32, height: u32, c: [f32; 4]) -> Linear {
    Linear {
        width,
        height,
        pixels: vec![c; (width * height) as usize],
    }
}

fn close(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
}

#[test]
fn levels_halve_from_half_or_quarter_size() {
    let full = bloom_levels([1280, 720], Quality::Full);
    assert_eq!(
        full,
        [[640, 360], [320, 180], [160, 90], [80, 45], [40, 22]]
    );
    let reduced = bloom_levels([1280, 720], Quality::Reduced);
    assert_eq!(reduced, [[320, 180], [160, 90], [80, 45]]);
    assert_eq!(
        bloom_levels([64, 36], Quality::Full),
        [[32, 18], [16, 9], [8, 4], [4, 2], [2, 1]]
    );
    assert_eq!(bloom_levels([3, 1], Quality::Full), [[1, 1]; 5]);
}

#[test]
fn each_level_is_drawn_from_the_one_before() {
    assert_eq!(
        bloom(&PostPass::Pixelate { cell: 4 }, [64, 36], Quality::Full),
        None
    );
    let threshold = color_row(Rgba::new(200, 200, 200, 255))[0];
    let half = Fx::ratio(1, 2);
    for (quality, count, first_offset) in [
        (Quality::Full, 5, half),
        (Quality::Reduced, 3, Fx::ratio(1, 4)),
    ] {
        let steps = downs(200, [1280, 720], quality);
        assert_eq!(steps.len(), count, "{quality:?}");
        let levels = bloom_levels([1280, 720], quality);
        for (k, s) in steps.iter().enumerate() {
            let input = if k == 0 {
                BloomTexture::Input
            } else {
                BloomTexture::Down(k - 1)
            };
            assert_eq!(
                (s.input, s.extra, s.output, s.size),
                (input, None, BloomTexture::Down(k), levels[k])
            );
            let row = if k == 0 {
                [threshold, first_offset, Fx::ONE, Fx::ZERO]
            } else {
                [Fx::ZERO, half, Fx::ZERO, Fx::ZERO]
            };
            assert_eq!(s.params[0], row, "{quality:?} level {k}");
            assert_eq!(s.params[1..], [[Fx::ZERO; 4]; 3]);
        }
    }
    let s = SHADERS
        .iter()
        .find(|s| s.name == "builtin-bloom-down")
        .unwrap();
    assert_eq!(s.kind, ShaderKind::Post);
    assert!(s.wgsl.contains("fn post(i: LnPostIn) -> vec4<f32>"));
}

#[test]
fn the_threshold_keeps_only_what_is_brighter() {
    let mut first = downs(0, [8, 8], Quality::Full).remove(0);
    first.params[0][0] = Fx::ratio(1, 5);
    let bright = bloom_step(&first, &filled(8, 8, [0.6, 0.3, 0.1, 1.0]), None).unwrap();
    assert_eq!([bright.width, bright.height], [4, 4]);
    let kept = [0.4, 0.2, 0.1 * 2.0 / 3.0, 2.0 / 3.0];
    assert!(
        bright.pixels.iter().all(|&p| close(p, kept)),
        "{:?}",
        bright.pixels[0]
    );
    let dim = bloom_step(&first, &filled(8, 8, [0.1, 0.15, 0.12, 1.0]), None).unwrap();
    assert!(
        dim.pixels.iter().all(|&p| p == [0.0; 4]),
        "{:?}",
        dim.pixels[0]
    );
    // Later levels have no threshold.
    let second = downs(255, [8, 8], Quality::Full).remove(1);
    let out = bloom_step(&second, &filled(4, 4, [0.1, 0.2, 0.15, 1.0]), None).unwrap();
    assert!(out.pixels.iter().all(|&p| close(p, [0.1, 0.2, 0.15, 1.0])));
}

#[test]
fn a_level_averages_the_input_it_covers() {
    let colour = [0.3, 0.2, 0.1, 1.0];
    for quality in [Quality::Full, Quality::Reduced] {
        let first = downs(0, [16, 16], quality).remove(0);
        let out = bloom_step(&first, &filled(16, 16, colour), None).unwrap();
        assert!(out.pixels.iter().all(|&p| close(p, colour)), "{quality:?}");
    }
    // A single lit texel away from the edges keeps its total, spread over the level.
    for (quality, ratio) in [(Quality::Full, 4.0), (Quality::Reduced, 16.0)] {
        let mut dot = filled(16, 16, [0.0; 4]);
        dot.pixels[6 * 16 + 5] = [1.0, 0.5, 0.25, 1.0];
        let first = downs(0, [16, 16], quality).remove(0);
        let out = bloom_step(&first, &dot, None).unwrap();
        let total = out
            .pixels
            .iter()
            .fold([0.0f32; 4], |t, p| std::array::from_fn(|c| t[c] + p[c]));
        assert!(
            close(total.map(|v| v * ratio), [1.0, 0.5, 0.25, 1.0]),
            "{quality:?} {total:?}"
        );
    }
}

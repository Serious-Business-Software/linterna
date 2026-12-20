//! CL contract tests 12 and 11: lights shade normal-mapped sprites. A sprite whose normal map faces left on its left
//! half and right on its right half, lit from the left, is brighter on its left half, matching
//! `s = clamp(dot(n, L) / h, 0, 2)` (decision 5) times the unmapped light within 3; its `flip_x` copy lit from the
//! right mirrors it; a quarter-turned `SpriteEx` turns the shading. A frame whose atlas has normal maps but whose
//! items have none draws byte for byte as the same frame without them, and a flat normal map lights as no map.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, OccluderShape, SpriteId, View,
};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

/// One unit per pixel, the origin at pixel (160, 90), y up.
const SIZE: [u32; 2] = [320, 180];
/// Normals tilted 45 degrees left, then right.
const LEFT: [u8; 3] = [38, 128, 218];
const RIGHT: [u8; 3] = [218, 128, 218];
const FLAT: [u8; 3] = [128, 128, 255];
const RADIUS: i32 = 150;

fn leak<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

/// The atlas page: 4x4 white, then the relief normal map (`LEFT LEFT RIGHT RIGHT`), then the flat one.
fn page() -> &'static [u8] {
    static PAGE: std::sync::OnceLock<&'static [u8]> = std::sync::OnceLock::new();
    PAGE.get_or_init(|| {
        let mut pixels = Vec::new();
        for _ in 0..4 {
            pixels.extend([255; 16]);
            for c in [LEFT, LEFT, RIGHT, RIGHT, FLAT, FLAT, FLAT, FLAT] {
                pixels.extend([c[0], c[1], c[2], 255]);
            }
        }
        let page = RgbaImage {
            width: 12,
            height: 4,
            pixels,
        };
        Box::leak(page.png_bytes().unwrap().into_boxed_slice())
    })
}

/// `hero` and `flat` (white, with the relief and flat normal maps) and `plain` (white, no map).
fn mapped() -> &'static Atlas {
    static ATLAS: std::sync::OnceLock<&'static Atlas> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| {
        Box::leak(Box::new(Atlas {
            pages: leak(vec![page()]),
            rects: leak(vec![
                AtlasRect::new(0, 0, 0, 4, 4),
                AtlasRect::new(0, 4, 0, 4, 4),
                AtlasRect::new(0, 8, 0, 4, 4),
            ]),
            sprites: leak(vec![
                AtlasSprite::new("hero", 0, 1),
                AtlasSprite::new("hero#normal", 1, 1),
                AtlasSprite::new("plain", 0, 1),
                AtlasSprite::new("flat", 0, 1),
                AtlasSprite::new("flat#normal", 2, 1),
            ]),
        }))
    })
}

/// The same white image as `plain`, in an atlas without normal maps.
fn bare() -> &'static Atlas {
    static ATLAS: std::sync::OnceLock<&'static Atlas> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| {
        Box::leak(Box::new(Atlas {
            pages: leak(vec![page()]),
            rects: leak(vec![AtlasRect::new(0, 0, 0, 4, 4)]),
            sprites: leak(vec![AtlasSprite::new("plain", 0, 1)]),
        }))
    })
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn sprite(sprite: SpriteId, flip_x: bool) -> DrawItem {
    DrawItem::Sprite {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(40), Fx::from_int(40)),
        sprite,
        frame: 0,
        flip_x,
        tint: Color::White,
        layer: 0,
    }
}

fn quarter_turned(sprite: SpriteId) -> DrawItem {
    DrawItem::SpriteEx {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(40), Fx::from_int(40)),
        sprite,
        frame: 0,
        flip_x: false,
        flip_y: false,
        angle: Angle::from_degrees(90),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        tint: Color::White,
        layer: 0,
    }
}

/// `item` lit by one white light at `light`, at ambient 0, on black.
fn capture(item: DrawItem, light: [i32; 2]) -> RgbaImage {
    capture_with(item, light, false)
}

/// `capture`, the light casting shadows when `shadows`, with a wall above the sprite where it shades nothing.
fn capture_with(item: DrawItem, light: [i32; 2], shadows: bool) -> RgbaImage {
    let mut list = DrawList::default();
    list.push(1, false, item);
    let light = DrawItem::LightEx {
        center: pos(light[0], light[1]),
        radius: Fx::from_int(RADIUS),
        color: Color::White,
        intensity: 160,
        shadows,
    };
    list.push(2, false, light);
    let wall = DrawItem::Occluder {
        origin: pos(-70, 80),
        shape: OccluderShape::Segments(vec![[
            Vec2Fx::ZERO,
            Vec2Fx::new(Fx::from_int(20), Fx::ZERO),
        ]]),
    };
    list.push(3, false, wall);
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(90),
    };
    let plan = RenderPlan::default();
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Black), 0, 0, 60);
    let mut capturer = Capturer::new().expect("gpu");
    capturer.capture_frame(&frame, SIZE).unwrap().0
}

fn lin(b: u8) -> f64 {
    let s = f64::from(b) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(l: f64) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let s = if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

/// Decision 5's factor at pixel `[x, y]` for texel normal `c` turned to `[nx, ny]` and a light at `light`, at the
/// default light height of one half.
fn factor([x, y]: [u32; 2], [nx, ny]: [f64; 2], light: [i32; 2]) -> f64 {
    let (wx, wy) = (f64::from(x) + 0.5 - 160.0, 90.0 - (f64::from(y) + 0.5));
    let (lx, ly) = (f64::from(light[0]) - wx, f64::from(light[1]) - wy);
    let h = 0.5 * f64::from(RADIUS);
    let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
    ((nx * lx + ny * ly + nz * h) / h).clamp(0.0, 2.0)
}

/// Checks that `mapped` at `at` is `plain` there scaled by `s` in linear light, within 3.
fn shaded(mapped: &RgbaImage, plain: &RgbaImage, at: [u32; 2], s: f64, what: &str) {
    let (got, base) = (mapped.pixel(at[0], at[1]), plain.pixel(at[0], at[1]));
    let want = to_srgb(lin(base[0]) * s);
    assert!(
        got[0].abs_diff(want) <= 3,
        "{what} at {at:?}: {got:?}, unmapped {base:?}, s {s:.3}, want {want}"
    );
}

const D: f64 = std::f64::consts::FRAC_1_SQRT_2;

#[test]
fn a_relief_lit_from_the_left_is_brighter_on_its_left() {
    let light = [-60, 0];
    let plain = capture(sprite(mapped().sprite("plain").unwrap(), false), light);
    let hero = capture(sprite(mapped().sprite("hero").unwrap(), false), light);
    let (left, right) = (hero.pixel(130, 90), hero.pixel(190, 90));
    assert!(left[0] > right[0] + 30, "left {left:?}, right {right:?}");
    for at in [[125, 90], [130, 70], [150, 110], [165, 90], [190, 100]] {
        let n = if at[0] < 160 { [-D, 0.0] } else { [D, 0.0] };
        shaded(&hero, &plain, at, factor(at, n, light), "relief");
    }
}

#[test]
fn a_shadow_casting_light_shades_the_relief_the_same() {
    let hero = || sprite(mapped().sprite("hero").unwrap(), false);
    let plain = capture_with(hero(), [-60, 0], false);
    let shadowed = capture_with(hero(), [-60, 0], true);
    for (x, y) in [(125, 90), (130, 70), (150, 110), (165, 90), (190, 100)] {
        let (a, b) = (plain.pixel(x, y), shadowed.pixel(x, y));
        assert!(a[0].abs_diff(b[0]) <= 1, "({x}, {y}): {a:?} against {b:?}");
    }
    assert!(shadowed.pixel(130, 90)[0] > shadowed.pixel(190, 90)[0] + 30);
}

#[test]
fn a_flipped_relief_lit_from_the_right_mirrors_it() {
    let hero = capture(sprite(mapped().sprite("hero").unwrap(), false), [-60, 0]);
    let flipped = capture(sprite(mapped().sprite("hero").unwrap(), true), [60, 0]);
    for (x, y) in [(125, 90), (130, 70), (150, 110), (165, 90), (190, 100)] {
        let (a, b) = (hero.pixel(x, y), flipped.pixel(319 - x, y));
        assert!(a[0].abs_diff(b[0]) <= 2, "({x}, {y}): {a:?} against {b:?}");
    }
}

#[test]
fn a_quarter_turn_turns_the_shading() {
    let light = [0, -60];
    let plain = capture(quarter_turned(mapped().sprite("plain").unwrap()), light);
    let hero = capture(quarter_turned(mapped().sprite("hero").unwrap()), light);
    // The left half turns to the bottom, facing down toward the light.
    let (bottom, top) = (hero.pixel(160, 120), hero.pixel(160, 60));
    assert!(bottom[0] > top[0] + 30, "bottom {bottom:?}, top {top:?}");
    for at in [[160, 125], [140, 100], [170, 80]] {
        let n = if at[1] > 90 { [0.0, -D] } else { [0.0, D] };
        shaded(&hero, &plain, at, factor(at, n, light), "turned");
    }
}

#[test]
fn unmapped_items_of_an_atlas_with_normal_maps_draw_as_before() {
    let light = [-60, 0];
    let with = capture(sprite(mapped().sprite("plain").unwrap(), false), light);
    let without = capture(sprite(bare().sprite("plain").unwrap(), false), light);
    assert_eq!(with.pixels, without.pixels);
}

#[test]
fn a_flat_normal_map_lights_as_no_map() {
    let light = [-60, 0];
    let plain = capture(sprite(mapped().sprite("plain").unwrap(), false), light);
    let flat = capture(sprite(mapped().sprite("flat").unwrap(), false), light);
    let worst = plain
        .pixels
        .iter()
        .zip(&flat.pixels)
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(worst <= Some(1), "{worst:?}");
}

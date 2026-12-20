//! CL contract test 13: a flat item drawn with `Alpha` over a normal-mapped sprite hides its relief, so it is lit as
//! it would be over an unmapped sprite; the same item drawn with `Add` writes no normal, so the relief stays.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::{
    Atlas, AtlasRect, AtlasSprite, BlendMode, Color, DrawItem, DrawList, Space, SpriteId, View,
};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];

fn leak<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

/// `hero` (4x4 white with a normal map facing left, then right) and `plain` (the same white, no map).
fn atlas() -> &'static Atlas {
    static ATLAS: std::sync::OnceLock<&'static Atlas> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| {
        let mut pixels = Vec::new();
        for _ in 0..4 {
            pixels.extend([255; 16]);
            for c in [
                [38, 128, 218],
                [38, 128, 218],
                [218, 128, 218],
                [218, 128, 218],
            ] {
                pixels.extend([c[0], c[1], c[2], 255]);
            }
        }
        let page = RgbaImage {
            width: 8,
            height: 4,
            pixels,
        };
        let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
        Box::leak(Box::new(Atlas {
            pages: leak(vec![bytes]),
            rects: leak(vec![
                AtlasRect::new(0, 0, 0, 4, 4),
                AtlasRect::new(0, 4, 0, 4, 4),
            ]),
            sprites: leak(vec![
                AtlasSprite::new("hero", 0, 1),
                AtlasSprite::new("hero#normal", 1, 1),
                AtlasSprite::new("plain", 0, 1),
            ]),
        }))
    })
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn sprite(sprite: SpriteId, x: i32, half: i32) -> DrawItem {
    DrawItem::Sprite {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(half), Fx::from_int(half)),
        sprite,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    }
}

/// A 80 unit `base` sprite at the origin, a 20 unit `plain` sprite over its right half drawn with `blend`, and a
/// white light to the left, at ambient 0.
fn capture(base: &str, blend: BlendMode) -> RgbaImage {
    let mut list = DrawList::default();
    list.push(1, false, sprite(atlas().sprite(base).unwrap(), 0, 40));
    let over = sprite(atlas().sprite("plain").unwrap(), 25, 10);
    list.push_blended(Space::World, 2, false, over, blend);
    let light = DrawItem::Light {
        center: pos(-60, 0),
        radius: Fx::from_int(150),
        color: Color::White,
        intensity: 160,
    };
    list.push(3, false, light);
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(90),
    };
    let plan = RenderPlan::default();
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Black), 0, 0, 60);
    let mut capturer = Capturer::new().expect("gpu");
    capturer.capture_frame(&frame, SIZE).unwrap().0
}

#[test]
fn an_alpha_item_over_a_relief_is_lit_flat() {
    let over_relief = capture("hero", BlendMode::Alpha);
    let over_plain = capture("plain", BlendMode::Alpha);
    // Under the item (pixels 175 to 195), lit as over an unmapped sprite.
    for (x, y) in [(178, 90), (185, 85), (192, 96)] {
        let (a, b) = (over_relief.pixel(x, y), over_plain.pixel(x, y));
        assert!(a[0].abs_diff(b[0]) <= 1, "({x}, {y}): {a:?} against {b:?}");
    }
    // Beside it, the relief turned away from the light stays darker.
    let (a, b) = (over_relief.pixel(170, 60), over_plain.pixel(170, 60));
    assert!(a[0] + 30 < b[0], "{a:?} against {b:?}");
}

#[test]
fn an_added_item_over_a_relief_keeps_it() {
    let over_relief = capture("hero", BlendMode::Add);
    let over_plain = capture("plain", BlendMode::Add);
    for (x, y) in [(178, 90), (185, 85), (192, 96)] {
        let (a, b) = (over_relief.pixel(x, y), over_plain.pixel(x, y));
        assert!(a[0] + 30 < b[0], "({x}, {y}): {a:?} against {b:?}");
    }
}

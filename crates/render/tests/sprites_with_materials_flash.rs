//! A sprite drawn with a material flashes too (HG-9): what the material returns moves toward the flash colour in linear
//! light, on the plain and the transformed atlas families, and keeps the material's alpha.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse, RenderPlan, ShaderSource};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Rgba, Space, SpriteId, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

/// 320x180 with a half height of 9 units: 10 px per unit, the origin at pixel (160, 90).
const SIZE: [u32; 2] = [320, 180];
const WHITE: [u8; 3] = [255; 3];
const RED: [u8; 3] = [255, 0, 0];
/// The sRGB of `Color::Black`, the background.
const BLACK: [u8; 3] = [10, 10, 12];
/// Red on the left half of the sprite and nothing on the right half.
const HALF_RED: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {
    return select(vec4<f32>(0.0), vec4<f32>(1.0, 0.0, 0.0, 1.0), i.uv.x < 0.5) * ln_sprite(i).a;
}
";
const SHADERS: &[ShaderSource] = &[ShaderSource::material("half_red", HALF_RED)];

/// One white 8 by 8 sprite.
fn white() -> SpriteId {
    let page = RgbaImage {
        width: 8,
        height: 8,
        pixels: [255; 4].repeat(64),
    };
    let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
    let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
        pages: Box::leak(vec![bytes].into_boxed_slice()),
        rects: Box::leak(vec![AtlasRect::new(0, 0, 0, 8, 8)].into_boxed_slice()),
        sprites: Box::leak(vec![AtlasSprite::new("white", 0, 1)].into_boxed_slice()),
    }));
    atlas.sprite("white").unwrap()
}

/// A plain sprite around pixel (80, 90) and a transformed one around (240, 90), 60 pixels a side, flashed by `flash`.
fn drawn(flash: Rgba) -> RgbaImage {
    let sprite = white();
    let half = Vec2Fx::new(Fx::from_int(3), Fx::from_int(3));
    let pos = |x| WorldPos::from_units(Fx::from_int(x), Fx::ZERO);
    let plain = DrawItem::Sprite {
        center: pos(-8),
        half,
        sprite,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    let scaled = DrawItem::SpriteEx {
        center: pos(8),
        half,
        sprite,
        frame: 0,
        flip_x: false,
        flip_y: false,
        angle: Angle::from_degrees(0),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        tint: Color::White,
        layer: 0,
    };
    let material = MaterialUse::new(MaterialId::new("half_red"), [Fx::ZERO; 4]);
    let mut list = DrawList::default();
    for (id, item) in [plain, scaled].into_iter().enumerate() {
        list.push_material_flashed(Space::World, id as u32, false, item, material, flash);
    }
    let view = View {
        center: pos(0),
        half_height: Fx::from_int(9),
    };
    let plan = RenderPlan::default();
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Black), 255, 0, 60);
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let (image, report) = capturer.capture_frame(&frame, SIZE).unwrap();
    assert!(report.fallbacks.is_empty(), "{:?}", report.fallbacks);
    image
}

fn near(p: [u8; 4], want: [u8; 3]) -> bool {
    (0..3).all(|i| p[i].abs_diff(want[i]) <= 3)
}

#[test]
fn the_flash_covers_what_the_material_draws_and_no_more() {
    // Half way in linear light from red to white is sRGB 188 in green and blue.
    for (alpha, want) in [(255, WHITE), (0, RED), (128, [255, 188, 188])] {
        let image = drawn(Rgba::new(255, 255, 255, alpha));
        for x in [80, 240] {
            let (left, right) = (image.pixel(x - 15, 90), image.pixel(x + 15, 90));
            assert!(near(left, want), "alpha {alpha} at {x}: {left:?}");
            assert!(near(right, BLACK), "alpha {alpha} at {x}: {right:?}");
        }
    }
}

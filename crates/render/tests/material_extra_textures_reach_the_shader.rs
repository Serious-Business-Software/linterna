//! A material's two extra textures (render contract, WGSL ABI: `ln_extra0` and `ln_extra1`) are the ones the plan
//! names for it with `material_params`: a sprite frame, a render target drawn earlier in the frame, or, when unset,
//! transparent black.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{
    MaterialId, MaterialUse, RenderPlan, ShaderSource, TargetDesc, TargetId, TextureRef,
};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Rgba, Space, SpriteId, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];
const SHADERS: &[ShaderSource] = &[
    ShaderSource::material(
        "show0",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_extra0(i.uv) * ln_sprite(i).a;\n}\n",
    ),
    ShaderSource::material(
        "show1",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_extra1(i.uv) * ln_sprite(i).a;\n}\n",
    ),
    ShaderSource::material(
        "unset",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_extra0(i.uv) + ln_extra1(i.uv);\n}\n",
    ),
];

/// The atlas of this test, made once (a frame draws sprites of one atlas): a white 8 by 8 sprite, and an 8 by 8
/// sprite whose left half is red and right half blue.
fn sprites() -> (SpriteId, SpriteId) {
    static SPRITES: std::sync::OnceLock<(SpriteId, SpriteId)> = std::sync::OnceLock::new();
    *SPRITES.get_or_init(make_sprites)
}

fn make_sprites() -> (SpriteId, SpriteId) {
    let texel = |x: u32| match x {
        0..8 => [255, 255, 255, 255],
        8..12 => [255, 0, 0, 255],
        _ => [0, 0, 255, 255],
    };
    let pixels = (0..128u32).flat_map(|i| texel(i % 16)).collect();
    let page = RgbaImage {
        width: 16,
        height: 8,
        pixels,
    };
    let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
    let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
        pages: Box::leak(vec![bytes].into_boxed_slice()),
        rects: Box::leak(
            vec![AtlasRect::new(0, 0, 0, 8, 8), AtlasRect::new(0, 8, 0, 8, 8)].into_boxed_slice(),
        ),
        sprites: Box::leak(
            vec![
                AtlasSprite::new("white", 0, 1),
                AtlasSprite::new("halves", 1, 1),
            ]
            .into_boxed_slice(),
        ),
    }));
    (
        atlas.sprite("white").unwrap(),
        atlas.sprite("halves").unwrap(),
    )
}

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn square(x: i32, y: i32) -> DrawItem {
    DrawItem::Sprite {
        center: at(x, y),
        half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(3)),
        sprite: sprites().0,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    }
}

fn pixel(image: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    image.pixels[i..i + 4].try_into().unwrap()
}

fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 1)
}

#[test]
fn sprite_frames_targets_and_unset_slots_reach_the_material() {
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let view = View {
        center: at(0, 0),
        half_height: Fx::from_int(9),
    };
    let mut plan = RenderPlan::default();
    // Target 1 holds only its clear colour; its own list draws nothing at layer 5.
    let far = View {
        center: at(100, 0),
        ..view
    };
    let desc = TargetDesc::new([16, 16], far)
        .layers(5..=5)
        .clear(Rgba::rgb(40, 160, 90));
    plan.target(TargetId(1), desc);
    let halves = TextureRef::Sprite {
        sprite: sprites().1,
        frame: 0,
    };
    let zero = [[Fx::ZERO; 4]; 4];
    plan.material_params(MaterialId::new("show0"), zero, [Some(halves), None]);
    let target = Some(TextureRef::Target(TargetId(1)));
    plan.material_params(MaterialId::new("show1"), zero, [None, target]);
    let mut list = DrawList::default();
    let names = [("show0", -8, 0), ("show1", 8, 0), ("unset", 0, -6)];
    for (id, (name, x, y)) in (0..).zip(names) {
        let m = MaterialUse::new(MaterialId::new(name), [Fx::ZERO; 4]);
        list.push_material(Space::World, id, false, square(x, y), m);
    }
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Dim), 255, 30, 60);
    let (image, report) = capturer.capture_frame(&frame, SIZE).expect("capture");
    assert!(
        report.warnings.is_empty() && report.fallbacks.is_empty(),
        "{report:?}"
    );
    let background = pixel(&image, 10, 10);
    // The first square (x 50 to 110, y 60 to 120) shows the sprite frame: red on its left, blue on its right.
    for y in [64, 90, 116] {
        assert_eq!(pixel(&image, 60, y), [255, 0, 0, 255], "red at 60, {y}");
        assert_eq!(pixel(&image, 100, y), [0, 0, 255, 255], "blue at 100, {y}");
    }
    // The second square (x 210 to 270) shows the target's clear colour.
    for (x, y) in [(214, 64), (240, 90), (266, 116)] {
        let got = pixel(&image, x, y);
        assert!(near(got, [40, 160, 90, 255]), "{x}, {y}: {got:?}");
    }
    // The third square (x 130 to 190, y 120 to 180) reads two unset slots: transparent, so the background stays.
    for (x, y) in [(134, 124), (160, 150), (186, 176)] {
        assert_eq!(pixel(&image, x, y), background, "{x}, {y}");
    }
}

//! Conformance test 23 of the render contract: materials interleaved with plain sprites, across layers, list order
//! and both spaces, draw in the same order as without materials (Fixed rule 10). Each material item here paints its
//! own parameters as a flat colour, so the frame without materials draws a plain fill of that colour in its place.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse, RenderPlan, ShaderSource};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, FillShape, Rgba, Space, SpriteId,
    View,
};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];
const FLAT: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return vec4<f32>(i.custom.rgb, 1.0) * ln_sprite(i).a;\n}\n";
const SHADERS: &[ShaderSource] = &[
    ShaderSource::material("flat", FLAT),
    ShaderSource::material("other", FLAT),
];
const FLAT_ID: MaterialId = MaterialId::new("flat");
const OTHER_ID: MaterialId = MaterialId::new("other");

/// One white 8 by 8 sprite, in an atlas of its own made once (a frame draws sprites of one atlas).
fn white() -> SpriteId {
    static WHITE: std::sync::OnceLock<SpriteId> = std::sync::OnceLock::new();
    *WHITE.get_or_init(make_white)
}

fn make_white() -> SpriteId {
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

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn sprite(at: WorldPos, half: i32, tint: Color, layer: i8) -> DrawItem {
    DrawItem::Sprite {
        center: at,
        half: Vec2Fx::new(Fx::from_int(half), Fx::from_int(half)),
        sprite: white(),
        frame: 0,
        flip_x: false,
        tint,
        layer,
    }
}

fn linear(byte: u8) -> Fx {
    let s = f64::from(byte) / 255.0;
    let l = if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    };
    Fx((l * 65536.0).round() as i32)
}

/// One item drawn either with a material painting `rgb`, or plainly as a fill of `rgb`.
struct Painted {
    space: Space,
    at: WorldPos,
    half: i32,
    rgb: [u8; 3],
    layer: i8,
    material: MaterialId,
}

enum Item {
    Plain(Space, DrawItem),
    Painted(Painted),
}

fn list(items: &[Item], materials: bool) -> DrawList {
    let mut list = DrawList::default();
    for (n, item) in items.iter().enumerate() {
        let id = n as u32;
        match item {
            Item::Plain(space, item) => list.push_in(*space, id, false, item.clone()),
            Item::Painted(p) if materials => {
                let [r, g, b] = p.rgb.map(linear);
                let m = MaterialUse::new(p.material, [r, g, b, Fx::ZERO]);
                let item = sprite(p.at, p.half, Color::White, p.layer);
                list.push_material(p.space, id, false, item, m);
            }
            Item::Painted(p) => {
                let fill = DrawItem::Fill {
                    center: p.at,
                    half: Vec2Fx::new(Fx::from_int(p.half), Fx::from_int(p.half)),
                    shape: FillShape::Rect,
                    color: Rgba::rgb(p.rgb[0], p.rgb[1], p.rgb[2]),
                    layer: p.layer,
                };
                list.push_in(p.space, id, false, fill);
            }
        }
    }
    list
}

fn painted(space: Space, at: WorldPos, half: i32, rgb: [u8; 3], layer: i8, m: MaterialId) -> Item {
    Item::Painted(Painted {
        space,
        at,
        half,
        rgb,
        layer,
        material: m,
    })
}

fn capture(capturer: &mut Capturer, list: &DrawList, ambient: u8) -> RgbaImage {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let plan = RenderPlan::default();
    let frame = GameFrame::still(list, &plan, view, Some(Color::Dim), ambient, 30, 60);
    let (image, report) = capturer.capture_frame(&frame, SIZE).expect("capture");
    assert!(
        report.warnings.is_empty() && report.fallbacks.is_empty(),
        "{report:?}"
    );
    image
}

#[test]
fn interleaved_materials_draw_in_the_plain_order() {
    let w = Space::World;
    let items = [
        // Layer 1 draws over the layer 0 material pushed after it.
        Item::Plain(w, sprite(pos(-12, 2), 3, Color::Red, 1)),
        painted(w, pos(-10, 0), 3, [40, 90, 200], 0, FLAT_ID),
        // The same layer: list order decides, plain over material over plain.
        Item::Plain(w, sprite(pos(-6, 0), 3, Color::Green, 0)),
        painted(w, pos(-3, 1), 3, [220, 200, 30], 0, OTHER_ID),
        Item::Plain(w, sprite(pos(0, 0), 3, Color::Cyan, 0)),
        painted(w, pos(3, -1), 3, [200, 60, 160], 0, FLAT_ID),
        painted(w, pos(6, 0), 3, [120, 220, 120], 0, OTHER_ID),
        // Layer -1 draws first, under everything near it.
        painted(w, pos(8, 2), 4, [250, 140, 40], -1, FLAT_ID),
        Item::Plain(w, sprite(pos(11, -1), 3, Color::Blue, -2)),
        // Screen items draw over the world, plain and painted.
        painted(Space::Screen, pos(600, 300), 120, [30, 30, 30], 0, OTHER_ID),
        Item::Plain(Space::Screen, sprite(pos(700, 340), 100, Color::Yellow, 0)),
    ];
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    for ambient in [255, 120] {
        let with = capture(&mut capturer, &list(&items, true), ambient);
        let without = capture(&mut capturer, &list(&items, false), ambient);
        check(&with, &without, Class::Near).unwrap_or_else(|e| panic!("ambient {ambient}: {e}"));
    }
}

//! The material item families of the render contract (WGSL ABI): a material on a transformed sprite, a render target
//! drawn as a sprite and a fill is compiled for that family, places the item as its plain pipeline does (turns,
//! flips, source rectangles, ellipse edges) and its `ln_sprite` is the item's own colour. Each item is drawn once
//! plainly with a tint and once white with a material that multiplies `ln_sprite` by that tint (its parameters).

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, MaterialId, MaterialUse, RenderPlan, ShaderSource, TargetDesc, TargetId,
};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, FillShape, Rgba, SourceRect, Space,
    SpriteId, View,
};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];
const MUL: ShaderSource = ShaderSource::material(
    "mul",
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) * vec4<f32>(i.custom.rgb, 1.0);\n}\n",
);
const MUL_ID: MaterialId = MaterialId::new("mul");

/// An 8 by 8 sprite: its left half red, its top right quarter blue, its bottom right quarter white at alpha 128. It
/// is made once, since a frame draws sprites of one atlas.
fn sprite_id() -> SpriteId {
    static QUADS: std::sync::OnceLock<SpriteId> = std::sync::OnceLock::new();
    *QUADS.get_or_init(make_sprite)
}

fn make_sprite() -> SpriteId {
    let texel = |x: u32, y: u32| match (x < 4, y < 4) {
        (true, _) => [255, 0, 0, 255],
        (false, true) => [0, 0, 255, 255],
        (false, false) => [255, 255, 255, 128],
    };
    let pixels = (0..64u32).flat_map(|i| texel(i % 8, i / 8)).collect();
    let page = RgbaImage {
        width: 8,
        height: 8,
        pixels,
    };
    let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
    let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
        pages: Box::leak(vec![bytes].into_boxed_slice()),
        rects: Box::leak(vec![AtlasRect::new(0, 0, 0, 8, 8)].into_boxed_slice()),
        sprites: Box::leak(vec![AtlasSprite::new("quads", 0, 1)].into_boxed_slice()),
    }));
    atlas.sprite("quads").unwrap()
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn view(center: WorldPos) -> View {
    View {
        center,
        half_height: Fx::from_int(9),
    }
}

fn linear(srgb: [u8; 3]) -> [Fx; 4] {
    let l = |b: u8| {
        let s = f64::from(b) / 255.0;
        let v = if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        };
        Fx((v * 65536.0).round() as i32)
    };
    [l(srgb[0]), l(srgb[1]), l(srgb[2]), Fx::ZERO]
}

fn sprite_ex(at: WorldPos, quarter: u32, flips: [bool; 2], tint: Color) -> DrawItem {
    DrawItem::SpriteEx {
        center: at,
        half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
        angle: Angle(quarter << 30),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        sprite: sprite_id(),
        frame: 0,
        flip_x: flips[0],
        flip_y: flips[1],
        tint,
        layer: 0,
    }
}

fn target_item(at: WorldPos, quarter: u32, flips: [bool; 2], rgb: [u8; 3]) -> DrawItem {
    DrawItem::Target {
        center: at,
        half: Vec2Fx::new(Fx::from_int(2), Fx::ONE),
        target: TargetId(1),
        source: Some(SourceRect::new(16, 8, 40, 20)),
        angle: Angle(quarter << 30),
        flip_x: flips[0],
        flip_y: flips[1],
        tint: Rgba::rgb(rgb[0], rgb[1], rgb[2]),
        layer: 0,
    }
}

fn fill(at: WorldPos, shape: FillShape, color: Rgba) -> DrawItem {
    DrawItem::Fill {
        center: at,
        half: Vec2Fx::new(Fx::from_int(2), Fx::ONE),
        shape,
        color,
        layer: 0,
    }
}

/// A plan whose camera draws layers up to 4 and whose target 1, 80 by 40 pixels, holds a sprite and two fills on
/// layer 5, far from the main view.
fn plan() -> (RenderPlan, Vec<DrawItem>) {
    let mut plan = RenderPlan::default();
    let camera = CameraDesc::new(view(pos(0, 0))).layers(-8..=4);
    plan.camera(CameraId(0), camera);
    let far = view(pos(100, 0));
    let desc = TargetDesc::new(
        [80, 40],
        View {
            half_height: Fx::from_int(2),
            ..far
        },
    )
    .layers(5..=5)
    .clear(Rgba::rgb(20, 20, 20));
    plan.target(TargetId(1), desc);
    let content = |x: i32, c: Rgba| DrawItem::Fill {
        center: pos(100 + x, 0),
        half: Vec2Fx::new(Fx::from_int(1), Fx::from_int(1)),
        shape: FillShape::Rect,
        color: c,
        layer: 5,
    };
    let items = vec![
        content(-2, Rgba::rgb(250, 200, 0)),
        content(1, Rgba::rgb(0, 200, 250).with_alpha(160)),
    ];
    (plan, items)
}

fn capture(capturer: &mut Capturer, list: &DrawList, plan: &RenderPlan) -> RgbaImage {
    let frame = GameFrame::still(list, plan, view(pos(0, 0)), Some(Color::Dim), 255, 5, 60);
    let (image, report) = capturer.capture_frame(&frame, SIZE).expect("capture");
    assert!(
        report.warnings.is_empty() && report.fallbacks.is_empty(),
        "{report:?}"
    );
    image
}

#[test]
fn each_family_places_its_items_and_reads_its_own_colour() {
    let mut capturer = Capturer::with_shaders(&[MUL], None).expect("gpu");
    let (plan, content) = plan();
    let green = Color::Green.srgb();
    let orange = [200, 100, 50];
    let pink = Rgba::rgb(240, 130, 190).with_alpha(170);
    let places = [(-12, 5), (-6, 5), (0, 5), (6, 5), (12, 5)];
    let mut plain = DrawList::default();
    let mut painted = DrawList::default();
    for item in &content {
        plain.push(0, false, item.clone());
        painted.push(0, false, item.clone());
    }
    for (n, (x, y)) in places.into_iter().enumerate() {
        let (quarter, flips) = (n as u32 % 4, [n % 2 == 1, n >= 2]);
        let at = pos(x, y);
        plain.push(1, false, sprite_ex(at, quarter, flips, Color::Green));
        let item = sprite_ex(at, quarter, flips, Color::White);
        let m = MaterialUse::new(MUL_ID, linear(green));
        painted.push_material(Space::World, 1, false, item, m);
        let at = pos(x, y - 5);
        plain.push(2, false, target_item(at, quarter, flips, orange));
        let item = target_item(at, quarter, flips, [255; 3]);
        let m = MaterialUse::new(MUL_ID, linear(orange));
        painted.push_material(Space::World, 2, false, item, m);
        let shape = [FillShape::Rect, FillShape::Ellipse][n % 2];
        let at = pos(x, y - 10);
        plain.push(3, false, fill(at, shape, pink));
        let white = Rgba::rgb(255, 255, 255).with_alpha(170);
        let m = MaterialUse::new(MUL_ID, linear([240, 130, 190]));
        painted.push_material(Space::World, 3, false, fill(at, shape, white), m);
    }
    let want = capture(&mut capturer, &plain, &plan);
    let got = capture(&mut capturer, &painted, &plan);
    check(&got, &want, Class::Near).unwrap();
}

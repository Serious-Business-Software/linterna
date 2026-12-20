//! CL contract test 16: a plain shape, a polygon, a textured mesh with transparent corners, a target and a target
//! drawn with a material, each over a normal-mapped sprite, write a flat normal with mapped 0 exactly where they
//! cover (`(128, 128, 0, 255)` when fully covered), and leave the sprite's normals everywhere else.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, MaterialId, MaterialUse, RenderPlan, ShaderSource, TargetDesc, TargetId,
};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, FillShape, Rgba, Space, SpriteId,
    View,
};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

/// One unit per pixel, the origin at pixel (160, 90), y up.
const SIZE: [u32; 2] = [320, 180];
/// The normal map's left texel columns, then its right ones.
const A: [u8; 3] = [200, 90, 200];
const B: [u8; 3] = [60, 170, 220];
const FLAT: [u8; 4] = [128, 128, 0, 255];
const KEEP: ShaderSource = ShaderSource::material(
    "keep",
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n",
);

fn leak<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

/// `hero` (4x4 opaque white) with a normal map of columns `A A B B`, and `cut` (4x4 white, its corner texels
/// transparent) without one.
fn atlas() -> &'static Atlas {
    static ATLAS: std::sync::OnceLock<&'static Atlas> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| {
        let mut pixels = Vec::new();
        for y in 0..4 {
            pixels.extend([255; 16]);
            for c in [A, A, B, B] {
                pixels.extend([c[0], c[1], c[2], 255]);
            }
            for x in 0..4 {
                let corner = (x == 0 || x == 3) && (y == 0 || y == 3);
                pixels.extend([255, 255, 255, if corner { 0 } else { 255 }]);
            }
        }
        let page = RgbaImage {
            width: 12,
            height: 4,
            pixels,
        };
        let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
        Box::leak(Box::new(Atlas {
            pages: leak(vec![bytes]),
            rects: leak(vec![
                AtlasRect::new(0, 0, 0, 4, 4),
                AtlasRect::new(0, 4, 0, 4, 4),
                AtlasRect::new(0, 8, 0, 4, 4),
            ]),
            sprites: leak(vec![
                AtlasSprite::new("hero", 0, 1),
                AtlasSprite::new("hero#normal", 1, 1),
                AtlasSprite::new("cut", 2, 1),
            ]),
        }))
    })
}

fn sprite(name: &str) -> SpriteId {
    atlas().sprite(name).unwrap()
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(90),
    }
}

/// A plan whose camera draws layers up to 4 and whose target 1 (20 by 20, opaque) draws layer 5 far away.
fn plan() -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()).layers(-8..=4));
    let far = View {
        center: pos(500, 0),
        half_height: Fx::from_int(10),
    };
    let desc = TargetDesc::new([20, 20], far)
        .layers(5..=5)
        .clear(Rgba::rgb(20, 200, 20));
    plan.target(TargetId(1), desc);
    plan
}

fn target(x: i32, y: i32, half: i32) -> DrawItem {
    DrawItem::Target {
        center: pos(x, y),
        half: v(half, half),
        target: TargetId(1),
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::rgb(255, 255, 255),
        layer: 0,
    }
}

/// The normal buffer of a 120 unit mapped `hero` at the origin with `items` over it, lit, at ambient 40.
fn normals(items: impl FnOnce(&mut DrawList)) -> RgbaImage {
    let mut list = DrawList::default();
    let hero = DrawItem::Sprite {
        center: pos(0, 0),
        half: v(60, 60),
        sprite: sprite("hero"),
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    list.push(1, false, hero);
    items(&mut list);
    let light = DrawItem::Light {
        center: pos(0, 0),
        radius: Fx::from_int(200),
        color: Color::White,
        intensity: 255,
    };
    list.push(99, false, light);
    let plan = plan();
    let frame = GameFrame::still(&list, &plan, view(), Some(Color::Black), 40, 0, 60);
    let mut capturer = Capturer::with_shaders(&[KEEP], None).expect("gpu");
    capturer.capture_normals(&frame, SIZE).unwrap()
}

/// The stored bytes of texel colour `c` mapped and fully covering (rules 7 and 13).
fn mapped(c: [u8; 3]) -> [u8; 4] {
    let d = c.map(|b| (f64::from(b) - 128.0) / 127.0);
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let enc = |x: f64| ((x / len * 127.0).round() + 128.0) as u8;
    [enc(d[0]), enc(d[1]), 255, 255]
}

fn check(image: &RgbaImage, [x, y]: [u32; 2], want: [u8; 4], what: &str) {
    let p = image.pixel(x, y);
    let close = (0..4).all(|i| p[i].abs_diff(want[i]) <= 1);
    assert!(close, "{what} at ({x}, {y}): {p:?}, want {want:?}");
}

#[test]
fn a_plain_shape_writes_flat_where_it_covers() {
    let image = normals(|list| {
        let rect = DrawItem::Rect {
            center: pos(-40, 40),
            half: v(8, 8),
            color: Color::Red,
        };
        list.push(2, false, rect);
    });
    check(&image, [120, 50], FLAT, "inside");
    check(&image, [120, 62], mapped(A), "below");
}

#[test]
fn a_polygon_writes_flat_where_it_covers() {
    let image = normals(|list| {
        let triangle = DrawItem::Polygon {
            origin: pos(20, 40),
            points: vec![v(0, 0), v(16, 0), v(0, 16)],
            indices: vec![0, 1, 2],
            color: Rgba::rgb(200, 30, 30),
            layer: 0,
        };
        list.push(2, false, triangle);
    });
    check(&image, [184, 46], FLAT, "inside");
    check(&image, [194, 36], mapped(B), "past the long side");
}

#[test]
fn a_textured_mesh_writes_flat_only_where_its_texels_cover() {
    let image = normals(|list| {
        let mesh = DrawItem::Mesh {
            origin: pos(-40, -30),
            sprite: sprite("cut"),
            frame: 0,
            points: vec![v(-10, -10), v(10, -10), v(10, 10), v(-10, 10)],
            uvs: vec![[0, 65535], [65535, 65535], [65535, 0], [0, 0]],
            indices: vec![0, 1, 2, 0, 2, 3],
            tint: Rgba::rgb(255, 255, 255),
            layer: 0,
        };
        list.push(2, false, mesh);
    });
    check(&image, [120, 120], FLAT, "middle");
    check(&image, [112, 112], mapped(A), "transparent corner");
    check(&image, [128, 128], mapped(A), "other transparent corner");
}

#[test]
fn a_target_writes_flat_where_it_covers() {
    let image = normals(|list| list.push(2, false, target(40, -30, 10)));
    check(&image, [200, 120], FLAT, "inside");
    check(&image, [200, 135], mapped(B), "below");
}

#[test]
fn a_target_with_a_material_writes_flat_where_it_covers() {
    let image = normals(|list| {
        let m = MaterialUse::new(MaterialId::new("keep"), [Fx::ZERO; 4]);
        list.push_material(Space::World, 2, false, target(-10, 0, 6), m);
        let fill = DrawItem::Fill {
            center: pos(-40, 0),
            half: v(6, 6),
            shape: FillShape::Rect,
            color: Rgba::rgb(10, 10, 200),
            layer: 0,
        };
        list.push_material(Space::World, 3, false, fill, m);
    });
    check(&image, [150, 90], FLAT, "target inside");
    check(&image, [150, 100], mapped(A), "target below");
    check(&image, [120, 90], FLAT, "fill inside");
    check(&image, [120, 100], mapped(A), "fill below");
}

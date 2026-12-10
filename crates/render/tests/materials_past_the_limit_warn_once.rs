//! Fixed rule 13 of the render contract: one frame draws at most 32 distinct materials. Items of any further material
//! draw plainly, and each such material is reported with one `MaterialDropped` warning, as other limits are.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse, RenderPlan, ShaderSource};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use render::capture::Capturer;
use render::compose::{FrameReport, GameFrame};
use render::material::MAX_MATERIALS;
use render::plan::PlanWarning;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];
/// Every material paints its item's coverage red.
const RED: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return vec4<f32>(1.0, 0.0, 0.0, 1.0) * ln_sprite(i).a;\n}\n";

/// `m00` to `m33`: two more materials than one frame may draw.
fn names() -> &'static [&'static str] {
    static NAMES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let name = |k: usize| -> &'static str { Box::leak(format!("m{k:02}").into_boxed_str()) };
        (0..MAX_MATERIALS + 2).map(name).collect()
    })
}

fn shaders() -> Vec<ShaderSource> {
    names()
        .iter()
        .map(|n| ShaderSource::material(n, RED))
        .collect()
}

/// One white 8 by 8 sprite, in an atlas of its own made once.
fn white() -> SpriteId {
    static WHITE: std::sync::OnceLock<SpriteId> = std::sync::OnceLock::new();
    *WHITE.get_or_init(|| {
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
    })
}

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn sprite(center: WorldPos) -> DrawItem {
    DrawItem::Sprite {
        center,
        half: Vec2Fx::new(Fx::ratio(1, 2), Fx::ratio(1, 2)),
        sprite: white(),
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    }
}

/// One sprite per material in list order: `m00` to `m31` in two rows away from the middle, `m32` and `m33` on the
/// middle row three units either side of the centre, then a second `m00` sprite at the centre.
fn scene() -> DrawList {
    let mut list = DrawList::default();
    let place = |k: usize| match k {
        0..16 => at(-15 + 2 * k as i32, 6),
        16..32 => at(-15 + 2 * (k as i32 - 16), -6),
        32 => at(-3, 0),
        _ => at(3, 0),
    };
    let names = names();
    for (k, name) in names.iter().enumerate() {
        let m = MaterialUse::new(MaterialId::new(name), [Fx::ZERO; 4]);
        list.push_material(Space::World, k as u32, false, sprite(place(k)), m);
    }
    let again = MaterialUse::new(MaterialId::new(names[0]), [Fx::ZERO; 4]);
    list.push_material(Space::World, 99, false, sprite(at(0, 0)), again);
    list
}

fn capture(capturer: &mut Capturer, list: &DrawList) -> (RgbaImage, FrameReport) {
    let view = View {
        center: at(0, 0),
        half_height: Fx::from_int(9),
    };
    let plan = RenderPlan::default();
    let frame = GameFrame::still(list, &plan, view, Some(Color::Dim), 255, 30, 60);
    capturer.capture_frame(&frame, SIZE).expect("capture")
}

fn pixel(image: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    image.pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn materials_past_the_32nd_draw_plainly_with_one_warning_each() {
    assert_eq!(MAX_MATERIALS, 32);
    let mut capturer = Capturer::with_shaders(&shaders(), None).expect("gpu");
    let names = names();
    let dropped = vec![
        PlanWarning::MaterialDropped(MaterialId::new(names[32])),
        PlanWarning::MaterialDropped(MaterialId::new(names[33])),
    ];
    for _ in 0..2 {
        let (image, report) = capture(&mut capturer, &scene());
        assert_eq!(report.warnings, dropped, "{report:?}");
        assert!(report.fallbacks.is_empty(), "{:?}", report.fallbacks);
        assert_eq!(
            pixel(&image, 160, 90),
            [255, 0, 0, 255],
            "the 33rd item uses m00"
        );
        assert_eq!(
            pixel(&image, 130, 90),
            [255; 4],
            "m32 draws the plain sprite"
        );
        assert_eq!(
            pixel(&image, 190, 90),
            [255; 4],
            "m33 draws the plain sprite"
        );
    }
    assert_eq!(
        dropped[0].to_string(),
        "material \"m32\" drawn plainly: at most 32 materials in one frame"
    );
}

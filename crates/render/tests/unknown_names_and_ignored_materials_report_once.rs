//! Conformance test 25 of the render contract: a material or post pass naming no registered shader, and a material on
//! a `Rect` or `Text`, give the plain or identity output exactly, with one report each per frame: unknown names as an
//! `unknown` fallback, ignored materials as one `MaterialIgnored` warning.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, MaterialId, MaterialUse, PostPass, PostStage, RenderPlan, ShaderSource,
};
use game::text::{Align, FontId};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use render::capture::Capturer;
use render::compose::{FrameReport, GameFrame};
use render::plan::PlanWarning;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];
const SHADERS: &[ShaderSource] = &[ShaderSource::material(
    "known",
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n",
)];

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

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn view() -> View {
    View {
        center: at(0, 0),
        half_height: Fx::from_int(9),
    }
}

/// A sprite, a rectangle and a line of text, each with `material` when one is given.
fn scene(material: Option<&'static str>) -> DrawList {
    let items = [
        DrawItem::Sprite {
            center: at(-8, 0),
            half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(3)),
            sprite: white(),
            frame: 0,
            flip_x: false,
            tint: Color::Cyan,
            layer: 0,
        },
        DrawItem::Rect {
            center: at(4, 2),
            half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(3)),
            color: Color::Red,
        },
    ];
    let text = DrawItem::Text {
        pos: at(40, 300),
        text: "LINTERNA".to_string(),
        font: FontId::DEFAULT,
        px: 32,
        color: Color::Yellow,
        align: Align::Left,
        max_width: None,
        layer: 0,
    };
    let mut list = DrawList::default();
    let all = items.into_iter().map(|i| (Space::World, i));
    for (id, (space, item)) in (0..).zip(all.chain([(Space::Screen, text)])) {
        match material {
            Some(name) => {
                let m = MaterialUse::new(MaterialId::new(name), [Fx::ZERO; 4]);
                list.push_material(space, id, false, item, m);
            }
            None => list.push_in(space, id, false, item),
        }
    }
    list
}

fn capture(
    capturer: &mut Capturer,
    list: &DrawList,
    plan: &RenderPlan,
) -> (RgbaImage, FrameReport) {
    let frame = GameFrame::still(list, plan, view(), Some(Color::Dim), 255, 30, 60);
    capturer.capture_frame(&frame, SIZE).expect("capture")
}

#[test]
fn unknown_material_names_draw_plainly_and_report_once() {
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let plan = RenderPlan::default();
    let (plain, report) = capture(&mut capturer, &scene(None), &plan);
    assert!(
        report.warnings.is_empty() && report.fallbacks.is_empty(),
        "{report:?}"
    );
    for _ in 0..2 {
        let (image, report) = capture(&mut capturer, &scene(Some("missing")), &plan);
        assert!(image == plain, "the plain pixels");
        assert_eq!(report.fallbacks.len(), 1, "{:?}", report.fallbacks);
        let text = &report.fallbacks[0];
        assert!(
            text.starts_with("shaders/missing.wgsl") && text.contains(": unknown: "),
            "{text}"
        );
    }
}

#[test]
fn unknown_post_passes_are_the_identity_and_report_once() {
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()));
    let (plain, _) = capture(&mut capturer, &scene(None), &plan);
    let custom = PostPass::Custom {
        shader: "nowhere",
        params: [[Fx::ZERO; 4]; 4],
        textures: [None, None],
    };
    plan.post(PostStage::Final, custom);
    let (image, report) = capture(&mut capturer, &scene(None), &plan);
    assert!(image == plain, "the identity");
    assert_eq!(report.fallbacks.len(), 1, "{:?}", report.fallbacks);
    assert!(
        report.fallbacks[0].contains(": unknown: "),
        "{:?}",
        report.fallbacks
    );
}

#[test]
fn materials_on_rects_and_text_are_ignored_with_one_warning_each() {
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let plan = RenderPlan::default();
    let (plain, _) = capture(&mut capturer, &scene(None), &plan);
    let (image, report) = capture(&mut capturer, &scene(Some("known")), &plan);
    assert!(image == plain, "the plain pixels");
    assert!(report.fallbacks.is_empty(), "{:?}", report.fallbacks);
    let ignored: Vec<&str> = report
        .warnings
        .iter()
        .filter_map(|w| match w {
            PlanWarning::MaterialIgnored { material, item } => {
                assert_eq!(*material, "known");
                Some(*item)
            }
            _ => None,
        })
        .collect();
    assert_eq!(ignored.len(), 2, "{:?}", report.warnings);
    assert_eq!(report.warnings.len(), 2, "{:?}", report.warnings);
}

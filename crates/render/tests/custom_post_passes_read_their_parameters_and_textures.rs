//! Custom post passes (render contract, R-4): a `PostPass::Custom` naming a game's post shader runs it with its
//! sixteen parameters, its extra textures (here a render target in slot 0) and the frame block describing the
//! pass's own area.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, PostPass, PostStage, RenderPlan, ShaderSource, TargetDesc, TargetId,
    TextureRef, Viewport,
};
use game::{Color, DrawItem, DrawList, Rgba, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::post::reference::Linear;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [96, 54];

const SHADERS: &[ShaderSource] = &[
    ShaderSource::post(
        "darken",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    let c = ln_source(i.uv);\n    return vec4<f32>(c.rgb * ln_param(1u).z, c.a);\n}\n",
    ),
    ShaderSource::post(
        "extra",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    return ln_extra0(i.uv);\n}\n",
    ),
    ShaderSource::post(
        "frame",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    let r = ln_frame.resolution;\n    return vec4<f32>(r.x / 1000.0, r.y / 1000.0, ln_frame.virtual_px, 1.0);\n}\n",
    ),
];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

fn rect(x: i32, y: i32, hx: i32, hy: i32, color: Color) -> DrawItem {
    DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
        color,
    }
}

fn scene() -> DrawList {
    let mut list = DrawList::default();
    list.push(1, false, rect(0, 0, 12, 6, Color::Gray));
    list.push(2, false, rect(-6, -2, 3, 2, Color::Red));
    list.push(3, false, rect(5, 3, 4, 2, Color::Cyan));
    list
}

fn custom(shader: &'static str, params: [[Fx; 4]; 4], slot0: Option<TextureRef>) -> PostPass {
    PostPass::Custom {
        shader,
        params,
        textures: [slot0, None],
    }
}

fn capture(capturer: &mut Capturer, list: &DrawList, plan: &RenderPlan) -> RgbaImage {
    let frame = GameFrame::still(list, plan, view(), Some(Color::Dim), 255, 30, 60);
    let (image, report) = capturer.capture_frame(&frame, SIZE).expect("capture");
    assert!(
        report.warnings.is_empty() && report.fallbacks.is_empty(),
        "{report:?}"
    );
    image
}

fn camera() -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()));
    plan
}

#[test]
fn a_custom_pass_reads_its_parameters() {
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let list = scene();
    let plain = capture(&mut capturer, &list, &camera());
    let mut params = [[Fx::ZERO; 4]; 4];
    params[1][2] = Fx::ratio(3, 10);
    let mut plan = camera();
    plan.post(PostStage::World, custom("darken", params, None));
    let darkened = capture(&mut capturer, &list, &plan);
    let mut expected = Linear::decode(&plain);
    for p in &mut expected.pixels {
        for c in &mut p[..3] {
            *c *= 0.3;
        }
    }
    check(&darkened, &expected.encode(), Class::Near).unwrap();
}

#[test]
fn a_custom_pass_reads_a_target_in_its_extra_slot() {
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let list = scene();
    // The target holds the scene at the output's size; drawn over the whole screen 1:1, it shows it exactly.
    let mut shown = list.clone();
    let item = DrawItem::Target {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx(16 * 65536), Fx::from_int(9)),
        target: TargetId(1),
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::rgb(255, 255, 255),
        layer: 5,
    };
    shown.push(9, false, item);
    let mut plan = camera();
    let desc = TargetDesc::new([96, 54], view())
        .layers(0..=0)
        .clear(Rgba::rgb(40, 0, 0));
    plan.target(TargetId(1), desc);
    let expected = capture(&mut capturer, &shown, &plan);
    let slot = Some(TextureRef::Target(TargetId(1)));
    plan.post(PostStage::Final, custom("extra", [[Fx::ZERO; 4]; 4], slot));
    let read = capture(&mut capturer, &list, &plan);
    check(&read, &expected, Class::Near).unwrap();
}

#[test]
fn the_frame_block_describes_the_pass_area() {
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let list = scene();
    let mut plan = RenderPlan::default();
    let pass = custom("frame", [[Fx::ZERO; 4]; 4], None);
    let right = CameraDesc::new(view())
        .viewport(Viewport::RIGHT_HALF)
        .post(pass);
    plan.camera(CameraId(0), right);
    let image = capture(&mut capturer, &list, &plan);
    let one = Linear {
        width: 1,
        height: 1,
        pixels: vec![[0.048, 0.054, (54.0 / 720.0) as f32, 1.0]],
    };
    let expected = one.encode().pixel(0, 0);
    for (x, y) in [(48, 0), (95, 53), (70, 20)] {
        let got = image.pixel(x, y);
        let near = (0..4).all(|c| got[c].abs_diff(expected[c]) <= 1);
        assert!(near, "pixel {x}, {y}: {got:?} against {expected:?}");
    }
    assert_ne!(
        image.pixel(47, 20),
        expected,
        "the left half is not the camera's"
    );
}

#[test]
fn repeated_draws_keep_steps_distinct_and_update_parameters() {
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let list = scene();
    let plain = capture(&mut capturer, &list, &camera());
    for factor in [2, 3, 1, 2] {
        let mut plan = camera();
        for value in [1, factor] {
            let mut params = [[Fx::ZERO; 4]; 4];
            params[1][2] = Fx::ratio(value, 4);
            plan.post(PostStage::World, custom("darken", params, None));
        }
        let actual = capture(&mut capturer, &list, &plan);
        let mut expected = Linear::decode(&plain);
        for p in &mut expected.pixels {
            for c in &mut p[..3] {
                *c *= factor as f32 / 16.0;
            }
        }
        check(&actual, &expected.encode(), Class::Near).unwrap();
    }
}

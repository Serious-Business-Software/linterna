//! Conformance test 26 (render contract, R-4): post stages keep their order and their areas. The World stage runs
//! before screen items and leaves the HUD untouched, the Final stage runs after them and processes it; two passes
//! in either order give the two results their CPU references give; a camera's chain changes only its rectangle and
//! a target's only the target. The output is 320 by 180 at ten pixels a unit, with edges on whole pixels.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, PostPass, PostStage, RenderPlan, TargetDesc, TargetId, Viewport,
};
use game::{Color, DrawItem, DrawList, Rgba, Space, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::post::reference::{Context, apply, apply_chain};
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn rect(x: i32, y: i32, hx: i32, hy: i32, color: Color) -> DrawItem {
    DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
        color,
    }
}

fn view(half_height: Fx) -> View {
    View {
        center: pos(0, 0),
        half_height,
    }
}

/// Shapes on layer 0, a HUD bar at the top left, and with `target` target 1 drawn 1:1 over pixels 80 to 240 by 45
/// to 135 on layer 5.
fn scene(target: bool) -> DrawList {
    let mut list = DrawList::default();
    list.push(1, false, rect(0, 0, 14, 8, Color::Gray));
    list.push(2, false, rect(-9, -4, 3, 2, Color::Red));
    list.push(3, false, rect(5, 3, 4, 2, Color::Blue));
    list.push(4, false, rect(1, -5, 2, 2, Color::Yellow));
    list.push(5, false, rect(-3, 4, 3, 1, Color::Green));
    // 1280 by 720 virtual units, a quarter of a pixel each here: pixels 5 to 45 by 7 to 23.
    list.push_in(Space::Screen, 6, false, rect(100, 60, 80, 32, Color::White));
    if target {
        let item = DrawItem::Target {
            center: pos(0, 0),
            half: Vec2Fx::new(Fx::from_int(8), Fx(9 * 32768)),
            target: TargetId(1),
            source: None,
            angle: Angle::ZERO,
            flip_x: false,
            flip_y: false,
            tint: Rgba::rgb(255, 255, 255),
            layer: 5,
        };
        list.push(9, false, item);
    }
    list
}

fn capture(capturer: &mut Capturer, list: &DrawList, plan: &RenderPlan) -> RgbaImage {
    let frame = GameFrame::still(
        list,
        plan,
        view(Fx::from_int(9)),
        Some(Color::Dim),
        255,
        30,
        60,
    );
    let (image, report) = capturer.capture_frame(&frame, SIZE).expect("capture");
    assert!(report.warnings.is_empty() && report.fallbacks.is_empty());
    image
}

/// One camera on the game's view with `world` and `last` in the two main stages.
fn staged(world: &[PostPass], last: &[PostPass]) -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view(Fx::from_int(9))));
    for pass in world {
        plan.post(PostStage::World, pass.clone());
    }
    for pass in last {
        plan.post(PostStage::Final, pass.clone());
    }
    plan
}

fn grade() -> PostPass {
    PostPass::Grade {
        exposure: Fx::from_int(1),
        contrast: Fx::ratio(3, 2),
        saturation: Fx::ratio(1, 2),
        tint: Rgba::new(255, 180, 120, 255),
    }
}

fn vignette() -> PostPass {
    PostPass::Vignette {
        strength: 255,
        radius: Fx::ratio(1, 2),
        color: Rgba::new(20, 30, 90, 255),
    }
}

fn reference(pass: &PostPass, input: &RgbaImage) -> RgbaImage {
    let virtual_px = (f64::from(SIZE[1]) / 720.0) as f32;
    apply(pass, input, &Context::new(virtual_px)).expect("a built-in")
}

/// `passes` applied in order on the CPU, rounded to bytes once at the end as a chain is.
fn chain_reference(passes: &[PostPass], input: &RgbaImage) -> RgbaImage {
    let virtual_px = (f64::from(SIZE[1]) / 720.0) as f32;
    apply_chain(passes, input, &Context::new(virtual_px)).expect("built-ins")
}

/// The `[x, y, w, h]` rectangle of `image`.
fn crop(image: &RgbaImage, [x0, y0, w, h]: [u32; 4]) -> RgbaImage {
    let rows = (y0..y0 + h).flat_map(|y| (x0..x0 + w).flat_map(move |x| image.pixel(x, y)));
    RgbaImage {
        width: w,
        height: h,
        pixels: rows.collect(),
    }
}

/// `image` with `patch` pasted at `[x, y]`.
fn paste(image: &RgbaImage, patch: &RgbaImage, [x, y]: [u32; 2]) -> RgbaImage {
    let mut out = image.clone();
    for row in 0..patch.height {
        let from = (row * patch.width * 4) as usize..((row + 1) * patch.width * 4) as usize;
        let at = (((y + row) * image.width + x) * 4) as usize;
        out.pixels[at..at + from.len()].copy_from_slice(&patch.pixels[from]);
    }
    out
}

#[test]
fn the_world_stage_leaves_the_hud_and_the_final_stage_processes_it() {
    let mut capturer = Capturer::new().expect("gpu");
    let list = scene(false);
    let plain = capture(&mut capturer, &list, &staged(&[], &[]));
    let world = capture(&mut capturer, &list, &staged(&[grade()], &[]));
    let last = capture(&mut capturer, &list, &staged(&[], &[grade()]));
    let (hud, floor) = ([20, 15], [200, 120]);
    assert_eq!(world.pixel(hud[0], hud[1]), plain.pixel(hud[0], hud[1]));
    assert_ne!(
        world.pixel(floor[0], floor[1]),
        plain.pixel(floor[0], floor[1])
    );
    assert_ne!(last.pixel(hud[0], hud[1]), plain.pixel(hud[0], hud[1]));
    check(&last, &reference(&grade(), &plain), Class::Near).unwrap();
    // Under the HUD the World stage equals the reference too.
    let hud_box = [5, 7, 40, 16];
    let expected = paste(&reference(&grade(), &plain), &crop(&plain, hud_box), [5, 7]);
    check(&world, &expected, Class::Near).unwrap();
}

#[test]
fn two_passes_in_either_order_give_their_two_results() {
    let mut capturer = Capturer::new().expect("gpu");
    let list = scene(false);
    let plain = capture(&mut capturer, &list, &staged(&[], &[]));
    let first = capture(&mut capturer, &list, &staged(&[], &[grade(), vignette()]));
    let second = capture(&mut capturer, &list, &staged(&[], &[vignette(), grade()]));
    let a = chain_reference(&[grade(), vignette()], &plain);
    let b = chain_reference(&[vignette(), grade()], &plain);
    check(&first, &a, Class::Near).unwrap();
    check(&second, &b, Class::Near).unwrap();
    assert!(check(&a, &b, Class::Near).is_err(), "the orders differ");
}

#[test]
fn a_camera_chain_stays_in_its_rectangle() {
    let mut capturer = Capturer::new().expect("gpu");
    let list = scene(false);
    let cameras = |post: bool| {
        let mut plan = RenderPlan::default();
        let v = view(Fx::from_int(9));
        plan.camera(
            CameraId(0),
            CameraDesc::new(v).viewport(Viewport::LEFT_HALF),
        );
        let mut right = CameraDesc::new(v).viewport(Viewport::RIGHT_HALF);
        if post {
            right = right.post(vignette());
        }
        plan.camera(CameraId(1), right);
        plan
    };
    let plain = capture(&mut capturer, &list, &cameras(false));
    let posted = capture(&mut capturer, &list, &cameras(true));
    let half = [160, 0, 160, 180];
    let expected = paste(
        &plain,
        &reference(&vignette(), &crop(&plain, half)),
        [160, 0],
    );
    check(&posted, &expected, Class::Near).unwrap();
    let left = [0, 0, 160, 180];
    check(&crop(&posted, left), &crop(&plain, left), Class::Exact).unwrap();
    assert_ne!(crop(&posted, half), crop(&plain, half));
}

#[test]
fn a_target_chain_stays_in_its_target() {
    let mut capturer = Capturer::new().expect("gpu");
    let list = scene(true);
    let targeted = |post: bool| {
        let mut plan = staged(&[], &[]);
        let mut desc = TargetDesc::new([160, 90], view(Fx(9 * 32768)))
            .layers(0..=0)
            .clear(Rgba::rgb(10, 10, 12));
        if post {
            desc = desc.post(vignette());
        }
        plan.target(TargetId(1), desc);
        plan
    };
    let plain = capture(&mut capturer, &list, &targeted(false));
    let posted = capture(&mut capturer, &list, &targeted(true));
    let area = [80, 45, 160, 90];
    let expected = paste(
        &plain,
        &reference(&vignette(), &crop(&plain, area)),
        [80, 45],
    );
    check(&posted, &expected, Class::Near).unwrap();
    assert_ne!(crop(&posted, area), crop(&plain, area));
}

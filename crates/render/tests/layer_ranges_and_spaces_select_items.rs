//! Conformance test 8 of the render contract: layer ranges and spaces pick each pass's items, lights are culled
//! per view, screen items draw once after the cameras, and a target's own list pairs with last tick's.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, MaterialId, MaterialUse, Quality, RenderPlan, TargetDesc, TargetId,
    Viewport,
};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space, View};
use render::plan::{
    BackendKind, DeviceCaps, Pass, PlanWarning, Resolved, items, lights, resolve, target_lists,
};

const CAPS: DeviceCaps = DeviceCaps {
    max_texture_side: 8192,
    float_render: true,
    backend: BackendKind::Metal,
};

fn at(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn view(x: i32) -> View {
    View {
        center: at(x),
        half_height: Fx::from_int(9),
    }
}

fn fill(layer: i8) -> DrawItem {
    DrawItem::Fill {
        center: at(0),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        shape: FillShape::Rect,
        color: Rgba::rgb(10, 20, 30),
        layer,
    }
}

fn rect() -> DrawItem {
    DrawItem::Rect {
        center: at(0),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: Color::Red,
    }
}

fn light(x: i32, radius: i32, color: Color, intensity: u8) -> DrawItem {
    DrawItem::Light {
        center: at(x),
        radius: Fx::from_int(radius),
        color,
        intensity,
    }
}

/// Index: 0 fill 5, 1 fill -5, 2 rect (layer 0), 3 fill 2, 4 light, 5 screen fill 9, 6 fill -2, 7 screen rect.
fn game_list() -> DrawList {
    let mut list = DrawList::default();
    list.push(0, false, fill(5));
    list.push(1, false, fill(-5));
    list.push(2, false, rect());
    list.push(3, false, fill(2));
    list.push(4, false, light(0, 4, Color::White, 255));
    list.push_in(Space::Screen, 5, false, fill(9));
    list.push(6, false, fill(-2));
    list.push_in(Space::Screen, 7, false, rect());
    list
}

fn passes(resolved: &Resolved, f: fn(&Pass) -> bool) -> Vec<Pass> {
    resolved.passes().iter().filter(|p| f(p)).cloned().collect()
}

#[test]
fn layer_ranges_and_spaces_select_items() {
    let mut plan = RenderPlan::default();
    plan.camera(
        CameraId(0),
        CameraDesc::new(view(0))
            .layers(-2..=2)
            .viewport(Viewport::LEFT_HALF),
    );
    plan.camera(
        CameraId(1),
        CameraDesc::new(view(0)).viewport(Viewport::RIGHT_HALF),
    );
    plan.target(
        TargetId(0),
        TargetDesc::new([32, 32], view(0)).layers(3..=127),
    );
    let (resolved, _) = resolve(&plan, [1280, 720], &CAPS, Quality::Full);
    let list = game_list();
    let mut warnings = Vec::new();
    let mut pick = |p: &Pass| items(&resolved, p, &list, &mut warnings);
    let cams = passes(&resolved, |p| matches!(p, Pass::Camera { .. }));
    // Sorted by layer, then list order; the rect is layer 0; lights and screen items are left out.
    assert_eq!(pick(&cams[0]), vec![6, 2, 3]);
    assert_eq!(pick(&cams[1]), vec![1, 6, 2, 3, 0]);
    let target = passes(&resolved, |p| matches!(p, Pass::Target { .. }));
    assert_eq!(pick(&target[0]), vec![0]);
    // Screen items draw once, in their own pass after every camera.
    let screens = passes(&resolved, |p| matches!(p, Pass::Screen { .. }));
    assert_eq!(screens.len(), 1);
    assert_eq!(pick(&screens[0]), vec![7, 5]);
    let screen_at = resolved
        .passes()
        .iter()
        .position(|p| matches!(p, Pass::Screen { .. }));
    let last_camera = resolved
        .passes()
        .iter()
        .rposition(|p| matches!(p, Pass::Camera { .. }));
    assert!(last_camera < screen_at);
    assert!(warnings.is_empty());
}

#[test]
fn lights_are_culled_per_view() {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view(0)));
    plan.target(TargetId(0), TargetDesc::new([160, 90], view(100)));
    let (resolved, _) = resolve(&plan, [1280, 720], &CAPS, Quality::Full);
    let mut list = DrawList::default();
    list.push(0, false, light(20, 5, Color::White, 255)); // reaches the camera's edge at 16 units
    list.push(1, false, light(30, 5, Color::White, 255)); // misses it
    list.push(2, false, light(0, 5, Color::Clear, 255));
    list.push(3, false, light(0, 5, Color::White, 0));
    list.push(4, false, light(0, 0, Color::White, 255));
    list.push_in(Space::Screen, 5, false, light(0, 5, Color::White, 255));
    list.push(6, false, light(95, 3, Color::Red, 9));
    list.push(7, false, rect());
    let camera = &passes(&resolved, |p| matches!(p, Pass::Camera { .. }))[0];
    let target = &passes(&resolved, |p| matches!(p, Pass::Target { .. }))[0];
    assert_eq!(lights(camera, &list, &view(0)), vec![0]);
    assert_eq!(lights(target, &list, &view(0)), vec![6]);
    let screen = &passes(&resolved, |p| matches!(p, Pass::Screen { .. }))[0];
    assert!(lights(screen, &list, &view(0)).is_empty());
    // The implicit camera lights through the game's view.
    let (plain, _) = resolve(&RenderPlan::default(), [1280, 720], &CAPS, Quality::Full);
    assert_eq!(lights(&plain.passes()[0], &list, &view(100)), vec![6]);
}

#[test]
fn a_list_target_draws_its_own_world_then_screen_items() {
    let mut plan = RenderPlan::default();
    let own = plan.target(TargetId(4), TargetDesc::new([64, 64], view(0)).list());
    own.push_in(Space::Screen, 1, false, fill(0));
    own.push(2, false, fill(1));
    own.push(3, false, light(0, 2, Color::White, 255));
    own.push(4, false, fill(-1));
    let (resolved, _) = resolve(&plan, [128, 72], &CAPS, Quality::Full);
    let target = &passes(&resolved, |p| matches!(p, Pass::Target { .. }))[0];
    let mut warnings = Vec::new();
    let own = &plan.targets()[0].2;
    assert_eq!(items(&resolved, target, own, &mut warnings), vec![3, 1, 0]);
    assert_eq!(lights(target, own, &view(50)), vec![2]);
}

#[test]
fn a_target_list_pairs_with_the_previous_ticks_list() {
    let mut prev = RenderPlan::default();
    prev.target(TargetId(1), TargetDesc::new([8, 8], view(0)).list())
        .push(1, false, fill(0));
    let mut curr = RenderPlan::default();
    curr.target(TargetId(1), TargetDesc::new([8, 8], view(0)).list())
        .push(1, false, fill(3));
    curr.target(TargetId(2), TargetDesc::new([8, 8], view(0)).list())
        .push(1, false, fill(4));
    let (before, now) = target_lists(&prev, &curr, TargetId(1)).unwrap();
    assert_eq!((before, now), (&prev.targets()[0].2, &curr.targets()[0].2));
    let (before, now) = target_lists(&prev, &curr, TargetId(2)).unwrap();
    assert!(std::ptr::eq(before, now), "a new target pairs with itself");
    assert!(target_lists(&prev, &curr, TargetId(3)).is_none());
    assert!(target_lists(&curr, &prev, TargetId(2)).is_none());
}

#[test]
fn materials_on_items_that_cannot_take_one_are_reported() {
    let (resolved, _) = resolve(&RenderPlan::default(), [64, 36], &CAPS, Quality::Full);
    let flash = MaterialUse::new(MaterialId::new("flash"), [Fx::ZERO; 4]);
    let mut list = DrawList::default();
    list.push_material(Space::World, 1, false, rect(), flash);
    list.push_material(Space::World, 2, false, fill(0), flash);
    let mut warnings = Vec::new();
    assert_eq!(
        items(&resolved, &resolved.passes()[0], &list, &mut warnings),
        vec![0, 1]
    );
    let ignored = PlanWarning::MaterialIgnored {
        material: "flash",
        item: "Rect",
    };
    assert_eq!(warnings, vec![ignored]);
}

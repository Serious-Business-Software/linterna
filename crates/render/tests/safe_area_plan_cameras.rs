//! The safe area through the render plan (F-159): the implicit camera the composer draws with, the pointer camera
//! and the listener camera all fit the game's view inside the safe part of the screen, so a touch lands where the
//! world is drawn. Cameras a plan declares keep their own view, and no insets leave every camera as it was.

use fixed::{Fx, WorldPos};
use game::View;
use game::render::{CameraDesc, CameraId, Quality, RenderPlan, Viewport};
use game::{Color, DrawItem, DrawList};
use render::draw_list::camera_for_view_in;
use render::plan::{
    BackendKind, DeviceCaps, Pass, lights, lights_in, listener_camera, listener_camera_in,
    pointer_camera, pointer_camera_in, resolve,
};

const CAPS: DeviceCaps = DeviceCaps {
    max_texture_side: 8192,
    float_render: true,
    backend: BackendKind::Vulkan,
};
const OUT: [u32; 2] = [2622, 1206];
const SAFE: [f32; 4] = [0.15, 0.0, 0.15, 0.05];

fn view(x: i32) -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(x), Fx::from_int(5)),
        half_height: Fx::from_int(9),
    }
}

fn camera_pass(plan: &RenderPlan) -> Pass {
    let (resolved, _) = resolve(plan, OUT, &CAPS, Quality::Full);
    let pass = resolved
        .passes()
        .iter()
        .find(|p| matches!(p, Pass::Camera { .. }));
    pass.cloned().expect("a camera pass")
}

#[test]
fn the_implicit_camera_fits_the_view_inside_the_safe_area() {
    let plan = RenderPlan::default();
    let aspect = OUT[0] as f32 / OUT[1] as f32;
    let want = camera_for_view_in(&view(3), aspect, SAFE);
    let pass = camera_pass(&plan);
    assert_eq!(pass.projection_in(&view(3), SAFE), Some(want));
    assert_eq!(pointer_camera_in(&plan, &view(3), OUT, SAFE), want);
    assert_eq!(listener_camera_in(&plan, &view(3), OUT, SAFE), want);
    assert_ne!(pass.projection(&view(3)), Some(want));
}

#[test]
fn no_insets_change_nothing() {
    let mut split = RenderPlan::default();
    split.camera(
        CameraId(0),
        CameraDesc::new(view(1)).viewport(Viewport::LEFT_HALF),
    );
    for plan in [RenderPlan::default(), split] {
        let pass = camera_pass(&plan);
        let zero = [0.0; 4];
        assert_eq!(
            pass.projection_in(&view(3), zero),
            pass.projection(&view(3))
        );
        assert_eq!(
            pointer_camera_in(&plan, &view(3), OUT, zero),
            pointer_camera(&plan, &view(3), OUT)
        );
        assert_eq!(
            listener_camera_in(&plan, &view(3), OUT, zero),
            listener_camera(&plan, &view(3), OUT)
        );
    }
}

#[test]
fn a_declared_camera_keeps_its_own_view() {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view(1)));
    let pass = camera_pass(&plan);
    assert_eq!(
        pass.projection_in(&view(3), SAFE),
        pass.projection(&view(3))
    );
    assert_eq!(
        pointer_camera_in(&plan, &view(3), OUT, SAFE),
        pointer_camera(&plan, &view(3), OUT)
    );
}

#[test]
fn lights_cull_against_the_safe_camera() {
    // A light just past the plain camera's left edge is inside the wider safe camera, whose view extends under
    // the covered left edge.
    let pass = camera_pass(&RenderPlan::default());
    let plain = pass.projection(&view(0)).expect("a camera");
    let edge = plain.half_extent_units[0] + 2.0;
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Light {
            center: WorldPos::from_units(Fx::from_int(-(edge as i32)), Fx::from_int(5)),
            radius: Fx::from_int(1),
            color: Color::White,
            intensity: 255,
        },
    );
    assert!(lights(&pass, &list, &view(0)).is_empty());
    assert_eq!(lights_in(&pass, &list, &view(0), SAFE), vec![0]);
}

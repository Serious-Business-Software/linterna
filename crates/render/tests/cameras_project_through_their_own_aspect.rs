//! Conformance test 5 of the render contract: each camera projects through the aspect of its own rectangle,
//! keeping the 16:9 box around its view visible, and a plan without cameras has today's single camera.

use fixed::{Fx, WorldPos};
use game::View;
use game::render::{CameraDesc, CameraId, Quality, RenderPlan, Viewport};
use render::draw_list::camera_for_view;
use render::plan::{BackendKind, DeviceCaps, Pass, resolve};

const CAPS: DeviceCaps = DeviceCaps {
    max_texture_side: 8192,
    float_render: true,
    backend: BackendKind::Vulkan,
};

fn view(x: i32, half: i32) -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        half_height: Fx::from_int(half),
    }
}

fn camera_passes(plan: &RenderPlan, size: [u32; 2]) -> Vec<Pass> {
    let (resolved, _) = resolve(plan, size, &CAPS, Quality::Full);
    resolved
        .passes()
        .iter()
        .filter(|p| matches!(p, Pass::Camera { .. }))
        .cloned()
        .collect()
}

#[test]
fn cameras_project_through_their_own_aspect() {
    let game_view = view(0, 9);
    for size in [[1280, 720], [1279, 719], [720, 1280], [1, 1]] {
        let mut plan = RenderPlan::default();
        plan.camera(
            CameraId(0),
            CameraDesc::new(view(5, 4)).viewport(Viewport::LEFT_HALF),
        );
        plan.camera(
            CameraId(1),
            CameraDesc::new(view(-5, 6)).viewport(Viewport::quadrant(3)),
        );
        plan.camera(CameraId(2), CameraDesc::new(view(0, 2)));
        for pass in camera_passes(&plan, size) {
            let Pass::Camera {
                rect,
                view: Some(v),
                ..
            } = &pass
            else {
                panic!("{pass:?}");
            };
            let camera = pass.projection(&game_view).unwrap();
            let aspect = rect[2] as f32 / rect[3] as f32;
            assert_eq!(camera, camera_for_view(v, aspect), "{size:?} {pass:?}");
            assert_eq!(camera.center, v.center);
            let half = v.half_height.0 as f32 / 65536.0;
            assert!(
                camera.half_extent_units[1] >= half * 0.9999,
                "{size:?} {camera:?}"
            );
            assert!(
                camera.half_extent_units[0] >= half * 16.0 / 9.0 * 0.9999,
                "{size:?}"
            );
        }
    }
}

#[test]
fn a_narrow_viewport_widens_both_extents_together() {
    let mut plan = RenderPlan::default();
    plan.camera(
        CameraId(0),
        CameraDesc::new(view(0, 9)).viewport(Viewport::LEFT_HALF),
    );
    let passes = camera_passes(&plan, [1280, 720]);
    let camera = passes[0].projection(&view(99, 99)).unwrap();
    // 640 by 720 is narrower than 16:9, so the half width stays 16, and the half height grows to 18.
    assert!(
        (camera.half_extent_units[0] - 16.0).abs() < 1e-4,
        "{camera:?}"
    );
    assert!(
        (camera.half_extent_units[1] - 18.0).abs() < 1e-4,
        "{camera:?}"
    );
}

#[test]
fn the_implicit_camera_is_todays_camera() {
    let game_view = view(3, 7);
    for size in [[1280, 720], [1000, 1000], [333, 100]] {
        let passes = camera_passes(&RenderPlan::default(), size);
        assert_eq!(passes.len(), 1);
        let Pass::Camera {
            id,
            rect,
            view,
            ambient,
            clear,
            ..
        } = &passes[0]
        else {
            unreachable!()
        };
        assert_eq!((*id, *view, *ambient, *clear), (None, None, None, None));
        assert_eq!(*rect, [0, 0, size[0], size[1]]);
        let today = camera_for_view(&game_view, size[0] as f32 / size[1] as f32);
        assert_eq!(passes[0].projection(&game_view), Some(today));
    }
}

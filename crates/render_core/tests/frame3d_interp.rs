#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, Projection3d,
};
use game::render::{RenderPlan, Viewport};
use game::{Color, DrawList, View};
use render_core::frame3d::{build_frame_3d, build_frames_3d};
use render_core::game_frame::GameFrame;

fn box_at(pos: WorldPos3) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::Red),
        cast_shadows: false,
    }
}

fn split_screen_cameras() -> (Camera3d, Camera3d) {
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let mut left = Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::Y,
        proj,
    );
    left.viewport = Viewport::LEFT_HALF;
    let right_eye = WorldPos3::from_units(Fx::from_int(3), Fx::ZERO, Fx::ZERO);
    let mut right = Camera3d::look_at(
        right_eye,
        right_eye.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10))),
        Vec3Fx::Y,
        proj,
    );
    right.viewport = Viewport::RIGHT_HALF;
    (left, right)
}

#[test]
fn frame3d_camera_relative_positions_stay_submillimetre_far_from_origin() {
    let base = WorldPos3 {
        chunk: [50_000, 0, -50_000],
        local: [Fx::ONE, Fx::ZERO, Fx::ONE],
    };
    let cam = Camera3d::look_at(
        base,
        base.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10))),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    );
    let (mut prev, mut curr) = (DrawList3d::new(), DrawList3d::new());
    prev.set_camera(cam);
    curr.set_camera(cam);
    let mk = |z: Fx| box_at(base.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, z)));
    prev.push(7, mk(Fx::from_int(-4)));
    curr.push(7, mk(Fx::ratio(-9, 2))); // -4.5 m
    let frame = build_frame_3d(&prev, &curr, 0.25, 16.0 / 9.0).expect("active 3D frame");
    assert!((frame.opaque_draws[0].cam_rel_pos[2] - (-4.125)).abs() < 1e-4);
}

#[test]
fn each_split_screen_camera_gets_its_own_frame() {
    let (left, right) = split_screen_cameras();
    let mut list = DrawList3d::new();
    list.set_camera(left);
    list.add_camera(right);
    list.push(
        1,
        box_at(WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-5))),
    );
    let frames = build_frames_3d(&list, &list, 0.0, [320, 180]);
    assert_eq!(frames.len(), 2);
    assert_eq!(
        (frames[0].viewport_px, frames[1].viewport_px),
        ([0, 0, 160, 180], [160, 0, 160, 180])
    );
    let x = |i: usize| frames[i].opaque_draws[0].cam_rel_pos[0];
    assert!((x(0) - x(1) - 3.0).abs() < 1e-4);
}

#[test]
fn transparent_draws_sort_back_to_front_and_game_frame_tracks_has_3d() {
    let (mut prev, mut curr) = (DrawList3d::new(), DrawList3d::new());
    let cam = Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    );
    prev.set_camera(cam);
    curr.set_camera(cam);
    let mut glass = Material3d::pbr(Color::Cyan);
    glass.alpha_mode = AlphaMode3d::Blend;
    let mk_glass = |z: i32| DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(z)),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: glass,
        cast_shadows: false,
    };
    prev.push(1, mk_glass(-3));
    curr.push(1, mk_glass(-3));
    prev.push(2, mk_glass(-20));
    curr.push_snapped(2, mk_glass(-10));
    let frame = build_frame_3d(&prev, &curr, 0.5, 16.0 / 9.0).unwrap();
    assert_eq!(frame.transparent_draws.len(), 2);
    // Farthest (-10) draws before nearest (-3).
    assert_eq!(frame.transparent_draws[0].draw_id, 2);
    assert_eq!(frame.transparent_draws[1].draw_id, 1);

    let list_2d = DrawList::default();
    let plan = RenderPlan::default();
    let view = View {
        center: fixed::WorldPos::default(),
        half_height: Fx::from_int(10),
    };
    let still_2d = GameFrame::still(&list_2d, &plan, view, None, 255, 0, 60);
    assert!(!still_2d.has_3d());
    assert!(still_2d.is_legacy());

    let still_3d = GameFrame::still_3d(&list_2d, &curr, &plan, view, None, 255, 0, 60);
    assert!(still_3d.has_3d());
    assert!(!still_3d.is_legacy());
}

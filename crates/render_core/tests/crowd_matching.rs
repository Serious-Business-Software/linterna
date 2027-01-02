#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, Projection3d,
};
use render_core::frame3d::build_frame_3d;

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

fn boxes(items: &[(u32, i32)]) -> DrawList3d {
    let mut list = DrawList3d::new();
    let pos = WorldPos3::ORIGIN.offset(Vec3Fx::Z * Fx::from_int(-5));
    list.set_camera(Camera3d::look_at(
        WorldPos3::ORIGIN,
        pos,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ONE,
            far: Fx::from_int(100),
        },
    ));
    for &(id, x) in items {
        list.push(id, box_at(pos.offset(Vec3Fx::X * Fx::from_int(x))));
    }
    list
}

#[test]
fn gaps_and_insertions_keep_the_correct_previous_transforms() {
    let prev = boxes(&[(1, 0), (3, 2), (5, 4), (7, 6)]);
    let curr = boxes(&[(2, 8), (3, 8), (7, 8), (9, 8)]);
    let frame = build_frame_3d(&prev, &curr, 0.5, 1.).unwrap();
    let x = |id| {
        frame
            .opaque_draws
            .iter()
            .find(|i| i.draw_id == id)
            .unwrap()
            .cam_rel_pos[0]
    };
    assert_eq!([x(2), x(3), x(7), x(9)], [8., 5., 7., 8.]);
}

#[test]
fn unordered_and_repeated_ids_keep_first_match() {
    let prev = boxes(&[(3, 2), (1, 4), (3, 6)]);
    let curr = boxes(&[(3, 8), (1, 8)]);
    let frame = build_frame_3d(&prev, &curr, 0.5, 1.).unwrap();
    for item in frame.opaque_draws {
        assert_eq!(item.cam_rel_pos[0], if item.draw_id == 3 { 5. } else { 6. });
    }
}

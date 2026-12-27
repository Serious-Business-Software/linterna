//! Debug lines move as smoothly as the items they are drawn around, and stand still when a camera moves.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DebugLine3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, Projection3d,
};
use game::render::Viewport;
use game::{Color, Rgba};
use render_core::debug_lines3d::DebugLineVert3d;
use render_core::frame3d::{Frame3d, build_frame_3d, build_frames_3d};

fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn camera(eye: WorldPos3) -> Camera3d {
    let ahead = eye.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)));
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    Camera3d::look_at(eye, ahead, Vec3Fx::Y, projection)
}

fn line(from: WorldPos3, to: WorldPos3) -> DebugLine3d {
    DebugLine3d {
        from,
        to,
        color: Color::Rgba(Rgba::new(10, 20, 30, 40)),
        xray: false,
    }
}

/// A list seen from `eye`, with an upright line of length 1 from each place, under its id.
fn list(eye: WorldPos3, lines: &[(u32, WorldPos3)]) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(camera(eye));
    for &(id, from) in lines {
        list.push_debug_line(id, line(from, from.offset(Vec3Fx::Y)));
    }
    list
}

fn block(pos: WorldPos3) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::White),
        cast_shadows: false,
    }
}

fn half_way(before: &DrawList3d, now: &DrawList3d) -> Frame3d {
    build_frame_3d(before, now, 0.5, 1.0).unwrap()
}

/// Where each line starts, relative to the camera.
fn starts(frame: &Frame3d) -> Vec<[f32; 3]> {
    let ends = frame.debug_lines.depth_tested.chunks_exact(2);
    ends.map(|ends| ends[0].pos).collect()
}

#[test]
fn a_line_has_two_ends_in_its_own_colour_and_its_own_group() {
    let mut list = list(at(0, 0, 2), &[(1, at(1, 0, -3))]);
    list.push_debug_line(
        1,
        DebugLine3d {
            xray: true,
            ..line(at(0, 0, 0), at(0, 0, 1))
        },
    );
    let lines = half_way(&list, &list).debug_lines;
    let end = |pos| DebugLineVert3d {
        pos,
        color: [10, 20, 30, 40],
    };
    assert_eq!(
        lines.depth_tested,
        [end([1.0, 0.0, -5.0]), end([1.0, 1.0, -5.0])]
    );
    assert_eq!(lines.xray, [end([0.0, 0.0, -2.0]), end([0.0, 0.0, -1.0])]);
}

#[test]
fn a_line_moves_with_the_item_it_is_around() {
    let mut before = list(at(0, 0, 0), &[(5, at(0, 0, -5))]);
    before.push(5, block(at(0, 0, -5)));
    let mut now = list(at(2, 0, 0), &[(5, at(4, 0, -5))]);
    now.push(5, block(at(4, 0, -5)));
    let frame = half_way(&before, &now);
    assert_eq!(frame.opaque_draws[0].cam_rel_pos, [1.0, 0.0, -5.0]);
    assert_eq!(starts(&frame), [[1.0, 0.0, -5.0]]);
}

#[test]
fn a_line_stands_still_while_the_camera_moves() {
    let before = list(at(0, 0, 0), &[(5, at(0, 0, -5))]);
    let now = list(at(2, 0, 0), &[(5, at(0, 0, -5))]);
    assert_eq!(starts(&half_way(&before, &now)), [[-1.0, 0.0, -5.0]]);
    // A new line too, which has nothing to move from.
    let new = list(at(0, 0, 0), &[]);
    assert_eq!(starts(&half_way(&new, &now)), [[-1.0, 0.0, -5.0]]);
}

#[test]
fn lines_under_one_id_are_matched_in_order() {
    let before = list(
        at(0, 0, 0),
        &[(1, at(0, 0, -5)), (2, at(9, 0, -5)), (1, at(0, 4, -5))],
    );
    let now = list(
        at(0, 0, 0),
        &[(2, at(11, 0, -5)), (1, at(2, 0, -5)), (1, at(2, 4, -5))],
    );
    assert_eq!(
        starts(&half_way(&before, &now)),
        [[10.0, 0.0, -5.0], [1.0, 0.0, -5.0], [1.0, 4.0, -5.0]]
    );
}

#[test]
fn lines_jump_when_their_number_changes_or_their_item_snaps() {
    let before = list(at(0, 0, 0), &[(1, at(0, 0, -5)), (2, at(0, 0, -5))]);
    let more = [(1, at(4, 0, -5)), (1, at(6, 0, -5)), (2, at(4, 0, -5))];
    let mut now = list(at(0, 0, 0), &more);
    assert_eq!(
        starts(&half_way(&before, &now)),
        [[4.0, 0.0, -5.0], [6.0, 0.0, -5.0], [2.0, 0.0, -5.0]]
    );
    now.push_snapped(2, block(at(4, 0, -5)));
    assert_eq!(starts(&half_way(&before, &now))[2], [4.0, 0.0, -5.0]);
}

#[test]
fn every_camera_has_the_lines_relative_to_itself() {
    let mut list = list(at(0, 0, 0), &[(1, at(0, 0, -5))]);
    let mut left = camera(at(0, 0, 0));
    left.viewport = Viewport::LEFT_HALF;
    list.set_camera(left);
    let mut right = camera(at(3, 0, 0));
    right.viewport = Viewport::RIGHT_HALF;
    list.add_camera(right);
    let frames = build_frames_3d(&list, &list, 1.0, [64, 32]);
    let places: Vec<_> = frames.iter().map(starts).collect();
    assert_eq!(places, [[[0.0, 0.0, -5.0]], [[-3.0, 0.0, -5.0]]]);
}

#[test]
fn the_farthest_places_are_still_numbers() {
    let far = |chunk| WorldPos3 {
        chunk: [chunk; 3],
        local: [Fx(i32::MAX); 3],
    };
    let ends = [far(i32::MIN), far(i32::MAX)];
    let mut before = list(ends[1], &[]);
    before.push_debug_line(1, line(ends[0], ends[1]));
    let mut now = list(ends[0], &[]);
    now.push_debug_line(1, line(ends[1], ends[0]));
    let frame = half_way(&before, &now);
    assert_eq!(frame.debug_lines.depth_tested.len(), 2);
    for end in &frame.debug_lines.depth_tested {
        assert!(end.pos.iter().all(|v| v.is_finite()), "{end:?}");
    }
}

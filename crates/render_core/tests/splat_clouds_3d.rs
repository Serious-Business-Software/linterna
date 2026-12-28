//! Clouds of splats move between ticks like every other item.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Pose3d, Projection3d, SplatCloud3dId, SplatPack};
use game::render::Viewport;
use render_core::frame3d::{SplatInstance3d, build_frame_3d, build_frames_3d};

static PACK: SplatPack = SplatPack {
    blobs: &[],
    bounds: &[],
};
const CLOUD: SplatCloud3dId = SplatCloud3dId {
    pack: &PACK,
    index: 3,
};

fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn camera(eye: WorldPos3) -> Camera3d {
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let ahead = eye.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)));
    Camera3d::look_at(eye, ahead, Vec3Fx::Y, projection)
}

fn item(pos: WorldPos3, degrees: i32, scale: i32) -> DrawItem3d {
    DrawItem3d::SplatCloud {
        pose: Pose3d {
            pos,
            rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(degrees)),
        },
        scale: Vec3Fx::splat(Fx::from_int(scale)),
        cloud: CLOUD,
        tint: Color::White,
        cast_shadows: false,
    }
}

fn list(eye: WorldPos3, items: &[(u32, DrawItem3d)]) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(camera(eye));
    for (id, item) in items {
        list.push(*id, item.clone());
    }
    list
}

fn halfway(before: &DrawList3d, now: &DrawList3d) -> Vec<SplatInstance3d> {
    build_frame_3d(before, now, 0.5, 1.0)
        .expect("a frame")
        .splats
}

#[test]
fn a_cloud_moves_turns_and_grows_between_ticks() {
    let origin = at(0, 0, 0);
    let before = list(origin, &[(7, item(at(0, 0, -5), 0, 1))]);
    let now = list(origin, &[(7, item(at(2, 0, -5), 90, 3))]);
    let [found] = halfway(&before, &now)[..] else {
        panic!("one cloud")
    };
    assert_eq!((found.draw_id, found.item_index), (7, 0));
    assert_eq!(found.cloud, CLOUD);
    assert_eq!(found.cam_rel_pos, [1.0, 0.0, -5.0]);
    assert_eq!(found.scale, [2.0; 3]);
    // Half of a quarter turn.
    let eighth = std::f32::consts::FRAC_PI_8.sin_cos();
    let error = (found.rot[1] - eighth.0).abs() + (found.rot[3] - eighth.1).abs();
    assert!(error < 1e-4, "{:?}", found.rot);
}

#[test]
fn a_new_or_snapped_cloud_is_at_its_place_at_once() {
    let origin = at(0, 0, 0);
    let now = item(at(2, 0, -5), 0, 3);
    let before = list(origin, &[(7, item(at(0, 0, -5), 0, 1))]);
    let other_id = list(origin, &[(8, now.clone())]);
    let mut snapped = DrawList3d::new();
    snapped.set_camera(camera(origin));
    snapped.push_snapped(7, now);
    for list in [other_id, snapped] {
        let found = halfway(&before, &list);
        assert_eq!(found[0].cam_rel_pos, [2.0, 0.0, -5.0]);
        assert_eq!(found[0].scale, [3.0; 3]);
    }
}

#[test]
fn a_cloud_far_from_the_origin_is_as_exact_as_one_near_it() {
    // A million units out, where a single-precision number has steps of a sixteenth.
    let far = |x: i32| {
        let mut place = at(x, 0, 0);
        for _ in 0..40 {
            place = place.offset(Vec3Fx::new(Fx::from_int(25_000), Fx::ZERO, Fx::ZERO));
        }
        place.offset(Vec3Fx::new(Fx::ratio(1, 256), Fx::ZERO, Fx::from_int(-4)))
    };
    let mut eye = far(0);
    eye = eye.offset(Vec3Fx::new(-Fx::ratio(1, 256), Fx::ZERO, Fx::from_int(4)));
    let list = list(eye, &[(1, item(far(1), 0, 1))]);
    assert_eq!(
        halfway(&list, &list)[0].cam_rel_pos,
        [1.0 + 1.0 / 256.0, 0.0, -4.0]
    );
}

#[test]
fn every_camera_has_the_cloud_at_its_own_distance() {
    let mut list = list(at(0, 0, 0), &[(1, item(at(0, 0, -5), 0, 1))]);
    let mut second = camera(at(0, 0, 3));
    second.viewport = Viewport::FULL;
    list.add_camera(second);
    let frames = build_frames_3d(&list, &list, 1.0, [64, 64]);
    let places: Vec<_> = frames.iter().map(|f| f.splats[0].cam_rel_pos).collect();
    assert_eq!(places, [[0.0, 0.0, -5.0], [0.0, 0.0, -8.0]]);
}

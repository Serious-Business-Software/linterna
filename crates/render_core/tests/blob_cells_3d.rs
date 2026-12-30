//! All blobs of a picture share a number of cells: near ones keep what they asked for, far ones have fewer.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{Blob3, Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Projection3d};
use render_core::blob3d::blob_cells;
use render_core::frame3d::build_frames_3d;

const FULL: u64 = 262_144;

/// Blobs so many metres in front of the camera, or behind it, and how many cells they ask for.
fn list(blobs: &[(i32, u8)]) -> DrawList3d {
    let at = |z: i32| WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(z));
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(500),
    };
    list.set_camera(Camera3d::look_at(at(0), at(-10), Vec3Fx::Y, projection));
    for &(ahead, cells) in blobs {
        let mut blob = Blob3::new(Fx::ZERO);
        blob.ball(Vec3Fx::ZERO, Fx::ONE, 0).unwrap();
        let pose = Pose3d {
            pos: at(-ahead),
            rot: QuatFx::IDENTITY,
        };
        let item = DrawItem3d::Blob {
            pose,
            blob,
            colors: Vec::new(),
            material: Material3d::pbr(Color::Green),
            cells,
            cast_shadows: true,
        };
        list.push(1, item);
    }
    list
}

fn cells(list: &DrawList3d, most: u64) -> Vec<u32> {
    let frames = build_frames_3d(list, list, 1.0, [320, 200]);
    blob_cells(&frames, list, most).into_values().collect()
}

#[test]
fn a_few_blobs_have_what_they_ask_for_within_limits() {
    let list = list(&[(5, 32), (9, 20), (12, 0), (14, 200)]);
    assert_eq!(cells(&list, FULL), [32, 20, 4, 48]);
}

#[test]
fn far_blobs_have_half_and_then_a_quarter() {
    // The farthest first, so that the order in the list is not what counts.
    let far_first: Vec<_> = (0..100).map(|i| (300 - i, 32)).collect();
    let mut found = cells(&list(&far_first), FULL);
    found.reverse();
    assert!(found.is_sorted_by(|a, b| a >= b), "{found:?}");
    let count = |cells: u32| found.iter().filter(|c| **c == cells).count();
    assert!(
        count(32) >= 5 && count(16) >= 1 && count(8) >= 80,
        "{found:?}"
    );
    assert_eq!(count(32) + count(16) + count(8), 100);
    let used: u64 = found.iter().map(|c| u64::from(*c).pow(3)).sum();
    assert!(used <= FULL, "{used}");
    // Less at a lower level of detail.
    assert_eq!(cells(&list(&[(5, 32), (9, 32)]), 32_768 + 512), [32, 8]);
}

#[test]
fn what_is_behind_the_camera_comes_last() {
    let both = list(&[(-3, 32), (90, 32)]);
    assert_eq!(cells(&both, 40_000), [16, 32]);
}

#[test]
fn the_nearest_of_all_cameras_counts() {
    let mut both = list(&[(20, 32), (60, 32)]);
    let from = |z: i32| WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(z));
    let projection = both.cameras()[0].projection;
    assert_eq!(cells(&both, 40_000), [32, 16]);
    let second = Camera3d::look_at(from(-55), from(-70), Vec3Fx::Y, projection);
    both.add_camera(second);
    assert_eq!(cells(&both, 40_000), [16, 32]);
}

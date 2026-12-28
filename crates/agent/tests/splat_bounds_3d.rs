//! An agent's cameras frame a cloud of splats by the box around it, not by its scale.

use agent::spatial3d::scene_bounds;
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{DrawItem3d, DrawList3d, Pose3d, SpatialWorld3d, SplatCloud3dId, SplatPack};

/// The raw value of 1.
const ONE: i32 = 1 << 16;

static ROOM: SplatPack = SplatPack {
    blobs: &[],
    bounds: &[[[-4 * ONE, 0, -6 * ONE], [4 * ONE, 3 * ONE, 6 * ONE]]],
};

#[test]
fn a_scanned_room_is_framed_whole() {
    let mut list = DrawList3d::new();
    let cloud = |index| DrawItem3d::SplatCloud {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN.offset(Vec3Fx::new(Fx::from_int(10), Fx::ZERO, Fx::ZERO)),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        cloud: SplatCloud3dId { pack: &ROOM, index },
        tint: Color::White,
        cast_shadows: false,
    };
    list.push(1, cloud(0));
    let (middle, radius) = scene_bounds(&list, &SpatialWorld3d::new(), None);
    assert_eq!(middle, [10.0, 1.5, 0.0]);
    // Half the way from corner to corner.
    assert!(radius >= 7.3, "{radius}");
    // A cloud that the pack does not have changes nothing.
    list.push(2, cloud(1));
    assert_eq!(
        scene_bounds(&list, &SpatialWorld3d::new(), None),
        (middle, radius)
    );
}

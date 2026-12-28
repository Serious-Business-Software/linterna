//! An agent's cameras frame a cloud that takes light or follows bones by the box around it, as they do a plain one.

use agent::spatial3d::scene_bounds;
use fixed::{Fx, Vec3Fx};
use game::Color;
use game::d3::{
    DrawItem3d, DrawList3d, DrawSlice3d, Pose3d, SpatialWorld3d, SplatCloud3dId, SplatPack,
};

/// The raw value of 1.
const ONE: i32 = 1 << 16;

static ROOM: SplatPack = SplatPack {
    blobs: &[],
    bounds: &[[[-4 * ONE, 0, -6 * ONE], [4 * ONE, 3 * ONE, 6 * ONE]]],
};

#[test]
fn a_live_cloud_is_framed_whole() {
    let cloud = SplatCloud3dId {
        pack: &ROOM,
        index: 0,
    };
    let (pose, tint) = (Pose3d::default(), Color::White);
    let scale = Vec3Fx::splat(Fx::from_int(2));
    let plain = DrawItem3d::SplatCloud {
        pose,
        scale,
        cloud,
        tint,
        cast_shadows: false,
    };
    let live = DrawItem3d::LiveSplatCloud {
        pose,
        scale,
        cloud,
        tint,
        light: None,
        skin_pose: DrawSlice3d::default(),
        cast_shadows: false,
    };
    let [plain, live] = [plain, live].map(|item| {
        let mut list = DrawList3d::new();
        list.push(1, item);
        scene_bounds(&list, &SpatialWorld3d::new(), None)
    });
    assert_eq!(live, plain);
    assert_eq!(live.0, [0.0, 3.0, 0.0]);
}

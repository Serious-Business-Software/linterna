//! An agent's cameras frame a blob by the box around all of its parts, wherever it is and however it is turned.

use agent::spatial3d::scene_bounds;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{Blob3, DrawItem3d, DrawList3d, Material3d, Pose3d, SpatialWorld3d};

#[test]
fn a_blob_is_framed_whole() {
    let m = Fx::from_int;
    let mut blob = Blob3::new(Fx::ZERO);
    let (from, to) = (Vec3Fx::ZERO, Vec3Fx::new(m(8), m(0), m(0)));
    blob.capsule(from, to, Fx::ONE, 0).unwrap();
    let mut list = DrawList3d::new();
    let pose = Pose3d {
        pos: WorldPos3::from_units(m(10), m(1), m(0)),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(90)),
    };
    let item = DrawItem3d::Blob {
        pose,
        blob,
        colors: Vec::new(),
        material: Material3d::pbr(Color::Green),
        cells: 32,
        cast_shadows: false,
    };
    list.push(1, item);
    // 2 by 2 by 10 metres. A quarter turn takes what lay along x to where z falls.
    let (middle, radius) = scene_bounds(&list, &SpatialWorld3d::new(), None);
    let off = [0, 1, 2].map(|k| (middle[k] - [10.0, 1.0, -4.0][k]).abs());
    assert!(off.iter().all(|v| *v < 0.01), "{middle:?}");
    assert!((radius - 27.0_f32.sqrt()).abs() < 0.01, "{radius}");
}

//! An agent's cameras frame a generated mesh by the box around it, not by its scale.

use agent::spatial3d::scene_bounds;
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    DrawItem3d, DrawList3d, GeneratedMesh3d, Material3d, MeshData3d, Pose3d, SpatialWorld3d,
};

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

#[test]
fn a_wide_mesh_is_framed_whole() {
    let item = |mesh| DrawItem3d::GeneratedMesh {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN.offset(v(10, 0, 0)),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        mesh,
        material: Material3d::pbr(Color::White),
        textures: None,
        cast_shadows: false,
    };
    let slope = MeshData3d {
        positions: vec![v(-4, 0, -6), v(4, 3, 6), v(4, 0, -6)],
        indices: vec![0, 1, 2],
        ..MeshData3d::default()
    };
    let mut list = DrawList3d::new();
    list.push(1, item(GeneratedMesh3d::new(slope).unwrap()));
    let (middle, radius) = scene_bounds(&list, &SpatialWorld3d::new(), None);
    assert_eq!(middle, [10.0, 1.5, 0.0]);
    // Half the way from corner to corner.
    assert!((7.3..7.5).contains(&radius), "{radius}");
    // A mesh with nothing in it changes nothing.
    list.push(2, item(GeneratedMesh3d::default()));
    assert_eq!(
        scene_bounds(&list, &SpatialWorld3d::new(), None),
        (middle, radius)
    );
}

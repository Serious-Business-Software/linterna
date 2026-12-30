//! An agent's cameras and checks take a rigged mesh for as large as it is in its pose.

use agent::spatial3d::scene_bounds;
use fixed::{Affine3, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    DrawItem3d, DrawList3d, GeneratedMesh3d, Material3d, MeshData3d, Pose3d, RiggedMesh3d,
    SkinWeights3d, SpatialWorld3d,
};

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

#[test]
fn a_raised_arm_is_framed_too() {
    let data = MeshData3d {
        positions: vec![v(0, 0, 0), v(0, 2, 0), v(4, 2, 0)],
        indices: vec![0, 1, 2],
        ..MeshData3d::default()
    };
    let skin = [0, 0, 1].map(SkinWeights3d::one).to_vec();
    let mesh = RiggedMesh3d::new(GeneratedMesh3d::new(data).unwrap(), skin).unwrap();
    let middle = |raised: i32| {
        let mut list = DrawList3d::new();
        let bone = |by| Affine3::from_trs(by, QuatFx::IDENTITY, Vec3Fx::ONE);
        let skin_pose = list.alloc_skin_pose(&[bone(v(0, 0, 0)), bone(v(0, raised, 0))]);
        let item = DrawItem3d::RiggedMesh {
            pose: Pose3d {
                pos: WorldPos3::ORIGIN.offset(v(10, 0, 0)),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: mesh.clone(),
            skin_pose,
            material: Material3d::pbr(Color::White),
            textures: None,
            cast_shadows: false,
        };
        list.push(1, item);
        scene_bounds(&list, &SpatialWorld3d::new(), None).0
    };
    assert_eq!(middle(0), [12.0, 1.0, 0.0]);
    assert_eq!(middle(6), [12.0, 4.0, 0.0]);
}

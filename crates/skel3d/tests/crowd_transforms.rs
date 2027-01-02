//! Dense collider placement must preserve the sparse path's fixed-point rounding order.
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::d3::{DrawList3d, Pose3d};
use skel3d::{Bone3dId, BoneData3d, Skeleton3d, SkeletonData3d, SpringCollider3d, SpringRig3d};

#[test]
fn branching_pose_matches_individual_chains_and_inverse_binds() {
    let turn = |n| QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(n));
    let root = Affine3::from_trs(Vec3Fx::Y, turn(13), Vec3Fx::ONE);
    let bones = (0..32u16)
        .map(|i| BoneData3d {
            name: format!("b{i}"),
            parent: i.checked_sub(1).map(|p| Bone3dId(p / 2)),
            rest_pos: Vec3Fx::Z * Fx::ratio(i32::from(i), 31),
            rest_rot: turn(i32::from(i) - 12),
            rest_scale: Vec3Fx::new(Fx::ONE, Fx::ratio(7, 8), Fx::ONE),
            inverse_bind: Affine3::from_trs(Vec3Fx::Y, turn(4), Vec3Fx::ONE),
        })
        .collect();
    let rig = SkeletonData3d::new(bones)
        .unwrap()
        .with_root_transform(root);
    let body = Skeleton3d::new();
    let pose = body.evaluate(&rig);
    let colliders = [2, 4, 4, 7, 13, 19, 26, 31]
        .map(|i| SpringCollider3d::capsule(Bone3dId(i), Vec3Fx::X, Vec3Fx::Y, Fx::ONE));
    let place = |set: &[SpringCollider3d]| {
        let springs = SpringRig3d::new(&rig, 60, [])
            .unwrap()
            .with_colliders(&rig, set.iter().copied())
            .unwrap();
        springs
            .colliders_in_world(&rig, Pose3d::default(), &pose)
            .collect::<Vec<_>>()
    };
    let sparse: Vec<_> = colliders.iter().flat_map(|c| place(&[*c])).collect();
    assert_eq!(place(&colliders), sparse);
    let mut list = DrawList3d::new();
    let first = list.alloc_skin_pose(&[root]);
    let next = body.skin_pose(&rig, &mut list);
    assert_eq!(list.skin_slice(first), [root]);
    assert_eq!(
        list.skin_slice(next),
        rig.skinning_matrices(&rig.setup_world_transforms())
    );
}

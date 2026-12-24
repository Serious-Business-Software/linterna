mod support;

use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use skel3d::{Bone3dId, BoneData3d, MAX_BONES_3D, Skel3dError, SkeletonData3d};

#[test]
fn skeleton3d_rejects_bone_cycles_and_orders_parents_first() {
    assert_eq!(
        support::cyclic_two_bone_rig(),
        Err(Skel3dError::InvalidBoneTree)
    );
    let rig = support::two_bone_arm_fixture();
    let world = rig.setup_world_transforms();
    let skin = rig.skinning_matrices(&world);
    for m in skin {
        assert_eq!(m, Affine3::IDENTITY);
    }

    let reversed = SkeletonData3d::new(vec![
        BoneData3d {
            name: "child".into(),
            parent: Some(Bone3dId(1)),
            rest_pos: Vec3Fx::Y,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::from_trs(Vec3Fx::Y.neg(), QuatFx::IDENTITY, Vec3Fx::ONE),
        },
        BoneData3d {
            name: "parent".into(),
            parent: None,
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
    ])
    .expect("reversed bones should sort topologically");
    assert_eq!(reversed.bones()[0].name, "parent");
    assert_eq!(reversed.bones()[1].name, "child");
    assert_eq!(reversed.bones()[1].parent, Some(Bone3dId(0)));
    assert_eq!(reversed.mapped_bone(1), Some(Bone3dId(0)));
    assert_eq!(reversed.mapped_bone(0), Some(Bone3dId(1)));
    assert_eq!(
        reversed.skinning_matrices(&reversed.setup_world_transforms()),
        vec![Affine3::IDENTITY; 2]
    );

    let too_many: Vec<BoneData3d> = (0..=MAX_BONES_3D)
        .map(|i| BoneData3d {
            name: format!("b{i}"),
            parent: None,
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        })
        .collect();
    assert!(matches!(
        SkeletonData3d::new(too_many),
        Err(Skel3dError::TooManyBones { .. })
    ));

    let json = serde_json::to_vec(&rig).expect("serialize");
    let decoded: SkeletonData3d = serde_json::from_slice(&json).expect("deserialize");
    let hash_of = |s: &SkeletonData3d| {
        let mut h = StateHasher::new();
        s.hash_into(&mut h);
        h.finish()
    };
    assert_eq!(hash_of(&rig), hash_of(&decoded));
    let _ = Fx::ZERO;
}

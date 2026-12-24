use assets3d::Socket3d;
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::{DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d};
use skel3d::{BoneData3d, SkeletonData3d};

static DUMMY_PACK: ModelPack = ModelPack { blobs: &[] };

#[test]
fn draw_list_arena_slices_and_skeleton_data_sockets_roundtrip() {
    let rig = SkeletonData3d::new(vec![BoneData3d {
        name: "root".into(),
        parent: None,
        rest_pos: Vec3Fx::ZERO,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    }])
    .expect("valid rig")
    .with_sockets(vec![Socket3d {
        name: "head".into(),
        bone: Some(0),
        local_pos: Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
        local_rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
    }]);

    assert_eq!(rig.sockets().len(), 1);
    assert_eq!(rig.socket("head").and_then(|s| s.bone), Some(0));
    let json = serde_json::to_vec(&rig).expect("serialize rig");
    let dec: SkeletonData3d = serde_json::from_slice(&json).expect("deserialize rig");
    assert_eq!(rig, dec);

    let (mut h1, mut h2) = (StateHasher::new(), StateHasher::new());
    rig.hash_into(&mut h1);
    let rig2 = rig.clone().with_sockets(vec![]);
    rig2.hash_into(&mut h2);
    assert_ne!(h1.finish(), h2.finish());

    let mut list = DrawList3d::new();
    let skin_pose = list.alloc_skin_pose(&[Affine3::IDENTITY]);
    let morph_weights = list.alloc_morphs(&[(3, Fx::ratio(1, 2)), (7, Fx::ratio(-1, 4))]);
    list.push(
        11,
        DrawItem3d::SkinnedMesh {
            pose: Pose3d {
                pos: WorldPos3::ORIGIN,
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId {
                pack: &DUMMY_PACK,
                index: 0,
            },
            group_mask: 0b101,
            skin_pose,
            morph_weights,
            material_override: None,
            cast_shadows: true,
        },
    );
    assert_eq!(list.skin_slice(skin_pose), &[Affine3::IDENTITY]);
    assert_eq!(
        list.morph_slice(morph_weights),
        &[(3, Fx::ratio(1, 2)), (7, Fx::ratio(-1, 4))]
    );
}

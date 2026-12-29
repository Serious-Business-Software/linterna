use assets3d::Socket3d;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::{DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d};
use skel3d::{Bone3dId, BoneData3d, Skeleton3d, SkeletonData3d, select_top_8_morphs};

static DUMMY_PACK: ModelPack = ModelPack { blobs: &[] };

#[test]
fn morph_selector_picks_top_8_with_deterministic_index_tiebreak() {
    let mut weights = vec![Fx::ZERO; 20];
    for w in weights.iter_mut().take(12) {
        *w = Fx::ratio(1, 2);
    }
    weights[17] = Fx::ratio(-3, 4);
    let top = select_top_8_morphs(&weights);
    assert_eq!(top[0], (17, Fx::ratio(-3, 4)));
    for (slot, item) in top.iter().enumerate().skip(1) {
        assert_eq!(item.0, (slot - 1) as u16);
    }
}

#[test]
fn skeleton3d_socket_world_pose_and_draw_emission() {
    let id_aff = fixed::Affine3::IDENTITY;
    let rig = SkeletonData3d::new(vec![
        BoneData3d {
            name: "root".into(),
            parent: None,
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: id_aff,
        },
        BoneData3d {
            name: "hand".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-1)),
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: id_aff,
        },
    ])
    .expect("valid rig")
    .with_morph_defaults(vec![Fx::ZERO; 10])
    .expect("morphs")
    .with_sockets(vec![Socket3d {
        name: "hand_r".into(),
        bone: Some(1),
        local_pos: Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO),
        local_rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
    }]);

    let mut skel = Skeleton3d::new();
    assert_eq!(skel.equipment_mask, u64::MAX);
    skel.set_equipment_group(2, false);
    assert_eq!(skel.equipment_mask & (1 << 2), 0);
    skel.set_morph(9, Fx::ratio(-1, 2));

    // Rotate bone 0 via IK pose override and verify socket_world_pose follows rotated bone.
    let mut pose = rig.setup_pose_eval();
    pose.local[0].rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN);
    skel.set_pose_override(Some(pose));

    let root = Pose3d {
        pos: WorldPos3::from_units(Fx::from_int(10), Fx::ZERO, Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let wp = skel
        .socket_world_pose(&rig, root, "hand_r")
        .expect("socket exists");
    let expected_pos = Vec3Fx::new(Fx::from_int(9), Fx::ratio(1, 2), Fx::ZERO);
    let actual_pos = Vec3Fx::new(
        Fx(WorldPos3::ORIGIN.delta_raw(wp.pos)[0] as i32),
        Fx(WorldPos3::ORIGIN.delta_raw(wp.pos)[1] as i32),
        Fx(WorldPos3::ORIGIN.delta_raw(wp.pos)[2] as i32),
    );
    assert!((actual_pos - expected_pos).length() <= Fx::ratio(1, 100));
    assert!(
        (wp.rot.rotate(Vec3Fx::NEG_Z) - Vec3Fx::Z).length() <= Fx::ratio(1, 100),
        "bone +90Y + socket +90Y = +180Y, flipping -Z to +Z"
    );

    let mesh = Mesh3dId {
        pack: &DUMMY_PACK,
        index: 0,
    };
    let mut list = DrawList3d::new();
    skel.draw(42, root, Vec3Fx::ONE, mesh, &rig, &mut list);
    assert_eq!(list.items().len(), 1);
    let (draw_id, _, ref item) = list.items()[0];
    assert_eq!(draw_id, 42);
    match *item {
        DrawItem3d::SkinnedMesh {
            group_mask,
            skin_pose,
            morph_weights,
            ..
        } => {
            assert_eq!(group_mask, skel.equipment_mask);
            assert_eq!(list.skin_slice(skin_pose).len(), 2);
            assert_eq!(list.morph_slice(morph_weights)[0], (9, Fx::ratio(-1, 2)));
        }
        ref other => panic!("expected SkinnedMesh, got {other:?}"),
    }

    let bytes = serde_json::to_vec(&skel).expect("serialize");
    let decoded: Skeleton3d = serde_json::from_slice(&bytes).expect("deserialize");
    assert_eq!(skel, decoded);
    let (mut h1, mut h2) = (StateHasher::new(), StateHasher::new());
    skel.hash_into(&mut h1);
    decoded.hash_into(&mut h2);
    assert_eq!(h1.finish(), h2.finish());
}

#[test]
fn morph_selection_matches_stable_ranking_including_padding_and_extremes() {
    let mut weights = vec![Fx::ZERO; 12];
    weights.extend([Fx(i32::MIN), Fx(i32::MAX), Fx(-123), Fx(123)]);
    weights.extend((16..256).map(|i| Fx(i * 739 % 127 - 63)));
    for n in 0..=weights.len() {
        let mut ranked: Vec<_> = weights[..n].iter().copied().enumerate().collect();
        ranked.sort_by_key(|&(_, w)| std::cmp::Reverse(w.0.unsigned_abs()));
        let expected = std::array::from_fn(|i| {
            ranked
                .get(i)
                .map_or((0, Fx::ZERO), |&(id, w)| (id as u16, w))
        });
        assert_eq!(select_top_8_morphs(&weights[..n]), expected, "length {n}");
    }
    let mut capped = vec![Fx::ZERO; usize::from(u16::MAX) + 1];
    capped[usize::from(u16::MAX)] = Fx::ONE;
    assert_eq!(
        select_top_8_morphs(&capped),
        select_top_8_morphs(&capped[..8])
    );
}

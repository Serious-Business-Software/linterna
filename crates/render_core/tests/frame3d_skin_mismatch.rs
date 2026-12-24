#![cfg(feature = "d3")]

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d, Projection3d};
use render_core::frame3d::build_frame_3d;

static PACK_A: ModelPack = ModelPack { blobs: &[] };
static PACK_B: ModelPack = ModelPack { blobs: &[] };

fn cam() -> Camera3d {
    Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(6)),
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 5),
            far: Fx::from_int(50),
        },
    )
}

#[test]
fn mesh_or_bone_count_change_on_same_draw_id_snaps_skin_and_morphs() {
    let mesh_a = Mesh3dId {
        pack: &PACK_A,
        index: 0,
    };
    let mesh_b = Mesh3dId {
        pack: &PACK_B,
        index: 0,
    };
    let b_prev = [
        Affine3::from_trs(
            Vec3Fx::new(Fx::from_int(10), Fx::ZERO, Fx::ZERO),
            QuatFx::IDENTITY,
            Vec3Fx::ONE,
        ),
        Affine3::from_trs(
            Vec3Fx::new(Fx::from_int(20), Fx::ZERO, Fx::ZERO),
            QuatFx::IDENTITY,
            Vec3Fx::ONE,
        ),
    ];
    let b_curr = [
        Affine3::IDENTITY,
        Affine3::from_trs(
            Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO),
            QuatFx::IDENTITY,
            Vec3Fx::ONE,
        ),
    ];

    let mut prev = DrawList3d::new();
    prev.set_camera(cam());
    let ps = prev.push_skin_pose(&b_prev);
    let pm = prev.push_morph_weights(&[(0, Fx::ONE)]);
    prev.push(
        7,
        DrawItem3d::SkinnedMesh {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            mesh: mesh_a,
            group_mask: u64::MAX,
            skin_pose: ps,
            morph_weights: pm,
            material_override: None,
            cast_shadows: true,
        },
    );

    let mut curr = DrawList3d::new();
    curr.set_camera(cam());
    let cs = curr.push_skin_pose(&b_curr);
    let cm = curr.push_morph_weights(&[(1, Fx::ratio(1, 2))]);
    curr.push(
        7,
        DrawItem3d::SkinnedMesh {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            mesh: mesh_b,
            group_mask: u64::MAX,
            skin_pose: cs,
            morph_weights: cm,
            material_override: None,
            cast_shadows: true,
        },
    );

    let frame = build_frame_3d(&prev, &curr, 0.5, 1.0).expect("frame");
    assert!((frame.skin_palettes[0][0][0][3] - 0.0).abs() < 1e-4);
    assert!((frame.skin_palettes[0][1][0][3] - 2.0).abs() < 1e-4);
    assert_eq!(frame.morph_batches[0], vec![(1, 0.5)]);
}

#[test]
fn bone_count_change_on_same_mesh_snaps_morphs() {
    let mesh = Mesh3dId {
        pack: &PACK_A,
        index: 0,
    };
    let mut prev = DrawList3d::new();
    prev.set_camera(cam());
    let ps = prev.push_skin_pose(&[Affine3::IDENTITY, Affine3::IDENTITY]);
    let pm = prev.push_morph_weights(&[(0, Fx::ONE)]);
    prev.push(
        7,
        DrawItem3d::SkinnedMesh {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            mesh,
            group_mask: u64::MAX,
            skin_pose: ps,
            morph_weights: pm,
            material_override: None,
            cast_shadows: true,
        },
    );

    let mut curr = DrawList3d::new();
    curr.set_camera(cam());
    let cs = curr.push_skin_pose(&[Affine3::IDENTITY]);
    let cm = curr.push_morph_weights(&[(1, Fx::ratio(1, 2))]);
    curr.push(
        7,
        DrawItem3d::SkinnedMesh {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            mesh,
            group_mask: u64::MAX,
            skin_pose: cs,
            morph_weights: cm,
            material_override: None,
            cast_shadows: true,
        },
    );

    let frame = build_frame_3d(&prev, &curr, 0.5, 1.0).expect("frame");
    assert_eq!(frame.morph_batches[0], vec![(1, 0.5)]);
}

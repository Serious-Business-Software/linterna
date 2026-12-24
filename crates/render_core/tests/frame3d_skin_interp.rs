#![cfg(feature = "d3")]

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d, Projection3d};
use render_core::frame3d::{DrawKind3d, build_frame_3d, build_frames_3d};

static EMPTY_PACK: ModelPack = ModelPack { blobs: &[] };

fn posed_skinned(turn: Angle, morphs: &[(u16, Fx)], snap: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-5)),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    let bone = Affine3::from_trs(
        Vec3Fx::ZERO,
        QuatFx::from_axis_angle(Vec3Fx::X, turn),
        Vec3Fx::ONE,
    );
    let skin_pose = list.push_skin_pose(&[Affine3::IDENTITY, bone]);
    let morph_weights = list.push_morph_weights(morphs);
    let item = DrawItem3d::SkinnedMesh {
        pose: Pose3d {
            pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        mesh: Mesh3dId {
            pack: &EMPTY_PACK,
            index: 0,
        },
        group_mask: 0b1010,
        skin_pose,
        morph_weights,
        material_override: None,
        cast_shadows: true,
    };
    if snap {
        list.push_snapped(11, item);
    } else {
        list.push(11, item);
    }
    list
}

#[test]
fn skinned_mesh_interpolates_bones_morphs_and_respects_snap() {
    let rest = posed_skinned(Angle::from_degrees(0), &[(2, Fx::ZERO)], false);
    let turned = posed_skinned(
        Angle::QUARTER_TURN,
        &[(2, Fx::ONE), (5, Fx::ratio(-1, 2))],
        false,
    );
    let sin_at = |curr: &DrawList3d, alpha: f32| {
        -build_frame_3d(&rest, curr, alpha, 1.0)
            .unwrap()
            .skin_palettes[0][1][1][2]
    };
    assert!(sin_at(&turned, 0.0).abs() < 1e-3);
    assert!((sin_at(&turned, 1.0) - 1.0).abs() < 1e-3);
    assert!((0.45..0.75).contains(&sin_at(&turned, 0.5)));

    let mid = build_frame_3d(&rest, &turned, 0.5, 1.0).unwrap();
    assert!(matches!(
        mid.opaque_draws[0].kind,
        DrawKind3d::SkinnedMesh {
            group_mask: 0b1010,
            palette_index: 0,
            morph_index: 0,
            ..
        }
    ));
    let m = &mid.morph_batches[0];
    assert!(m.iter().any(|&(i, w)| i == 2 && (w - 0.5).abs() < 1e-3));
    assert!(m.iter().any(|&(i, w)| i == 5 && (w + 0.25).abs() < 1e-3));

    let snapped = posed_skinned(Angle::QUARTER_TURN, &[(2, Fx::ONE)], true);
    assert!((sin_at(&snapped, 0.5) - 1.0).abs() < 1e-3);

    let frames = build_frames_3d(&rest, &turned, 0.5, [64, 64]);
    assert_eq!(frames.len(), 1);
    assert!((0.45..0.75).contains(&-frames[0].skin_palettes[0][1][1][2]));
}

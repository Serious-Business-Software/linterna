#![cfg(feature = "d3")]

use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::L3dVertexWords;
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d, Projection3d};
use render::d3::skin::{SKIN_WGSL, blend_morph_vertices, build_skin_uniform};
use render_core::frame3d::build_frame_3d;

static EMPTY_PACK: ModelPack = ModelPack { blobs: &[] };

fn posed(turn: Angle, snap: bool) -> DrawList3d {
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
    let morph_weights = list.push_morph_weights(&[]);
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
        group_mask: u64::MAX,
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
fn skinned_mesh_interpolates_bones_and_respects_snap() {
    assert!(render::shader::portable_violations(SKIN_WGSL).is_empty());
    let rest = posed(Angle::from_degrees(0), false);
    let sin_at = |curr: &DrawList3d, alpha: f32| {
        -build_frame_3d(&rest, curr, alpha, 1.0)
            .unwrap()
            .skin_palettes[0][1][1][2]
    };
    let turned = posed(Angle::QUARTER_TURN, false);
    assert!(sin_at(&turned, 0.0).abs() < 1e-3);
    assert!((sin_at(&turned, 1.0) - 1.0).abs() < 1e-3);
    assert!((0.45..0.75).contains(&sin_at(&turned, 0.5)));
    assert!((sin_at(&posed(Angle::QUARTER_TURN, true), 0.5) - 1.0).abs() < 1e-3);
}

#[test]
fn skin_uniform_remaps_bone_palette_and_blends_cpu_morphs() {
    let custom = [
        [1.0f32, 0.0, 0.0, 2.0],
        [0.0, 1.0, 0.0, 3.0],
        [0.0, 0.0, 1.0, 4.0],
    ];
    let id = [
        [1.0f32, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    let u = build_skin_uniform(&[id, custom], &[1]);
    assert_eq!(u.bones[0], custom[0]);
    assert_eq!(u.bones[1], custom[1]);
    assert_eq!(u.bones[2], custom[2]);
    assert_eq!(u.bones[3], id[0]);

    let base = vec![L3dVertexWords {
        pos: [1.0f32.to_bits(), 0.0f32.to_bits(), 0.0f32.to_bits()],
        normal: [0.0f32.to_bits(), 1.0f32.to_bits(), 0.0f32.to_bits()],
        ..Default::default()
    }];
    let targets = vec![MorphTargetAsset3d {
        name: "smile".into(),
        pos_deltas: vec![[0.0f32.to_bits(), 2.0f32.to_bits(), 0.0f32.to_bits()]],
        normal_deltas: vec![[1.0f32.to_bits(), 0.0f32.to_bits(), 0.0f32.to_bits()]],
        tangent_deltas: vec![[0; 3]],
    }];
    let out = blend_morph_vertices(&base, &targets, &[(0, 0.5)]);
    assert!((f32::from_bits(out[0].pos[1]) - 1.0).abs() < 1e-5);
    assert!(f32::from_bits(out[0].normal[0]) > 0.4);
}

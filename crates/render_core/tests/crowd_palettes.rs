#![cfg(feature = "d3")]

//! Characters can share a pose without sharing their morphs or their motion history.
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d, Projection3d};
use render_core::frame3d::{DrawKind3d, build_frame_3d};

static PACK: ModelPack = ModelPack { blobs: &[] };

fn crowd(now: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    let pos = WorldPos3::ORIGIN.offset(Vec3Fx::Z * Fx::from_int(-5));
    list.set_camera(Camera3d::look_at(
        WorldPos3::ORIGIN,
        pos,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ONE,
            far: Fx::from_int(100),
        },
    ));
    let joint = |x| Affine3::from_trs(Vec3Fx::X * Fx::from_int(x), QuatFx::IDENTITY, Vec3Fx::ONE);
    let common = list.alloc_skin_pose(&[joint(if now { 10 } else { 0 })]);
    let other = list.alloc_skin_pose(&[joint(4)]);
    for id in 0..4 {
        let morph_weights = list.alloc_morphs(&[(0, Fx::ratio(id as i32, 4))]);
        let item = DrawItem3d::SkinnedMesh {
            pose: Pose3d {
                pos,
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId {
                pack: &PACK,
                index: 0,
            },
            group_mask: 1,
            skin_pose: if !now && id == 2 { other } else { common },
            morph_weights,
            material_override: None,
            cast_shadows: true,
        };
        if now && id == 3 {
            list.push_snapped(id, item);
        } else {
            list.push(id, item);
        }
    }
    list
}

#[test]
fn reuse_requires_both_endpoints_and_keeps_morphs_independent() {
    let frame = build_frame_3d(&crowd(false), &crowd(true), 0.5, 1.).unwrap();
    assert!(frame.shared_skin_palettes);
    assert_eq!(frame.skin_palettes.len(), 3);
    assert_eq!(frame.opaque_draws.len(), 4);
    for draw in frame.opaque_draws {
        let DrawKind3d::SkinnedMesh {
            palette_index,
            morph_index,
            ..
        } = draw.kind
        else {
            panic!("expected a mesh")
        };
        let x = frame.skin_palettes[palette_index as usize][0][0][3];
        assert_eq!(x, [5., 5., 7., 10.][draw.draw_id as usize]);
        assert_eq!(
            frame.morph_batches[morph_index as usize],
            [(0, draw.draw_id as f32 / 4.)]
        );
    }
}

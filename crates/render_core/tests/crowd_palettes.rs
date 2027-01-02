//! Characters in the same pose have one palette between them, whatever mesh each of them is, and keep their own morphs.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, GeneratedMesh3d, Material3d, Mesh3dId, MeshData3d, ModelPack,
    Pose3d, Projection3d, RiggedMesh3d, SkinWeights3d,
};
use render_core::frame3d::{DrawKind3d, Frame3d, build_frame_3d};

static PACK: ModelPack = ModelPack { blobs: &[] };

fn ahead() -> WorldPos3 {
    WorldPos3::ORIGIN.offset(Vec3Fx::Z * Fx::from_int(-5))
}

fn empty() -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ONE,
        far: Fx::from_int(100),
    };
    let camera = Camera3d::look_at(WorldPos3::ORIGIN, ahead(), Vec3Fx::Y, projection);
    list.set_camera(camera);
    list
}

fn place() -> Pose3d {
    Pose3d {
        pos: ahead(),
        rot: QuatFx::IDENTITY,
    }
}

fn joint(x: i32) -> Affine3 {
    Affine3::from_trs(Vec3Fx::X * Fx::from_int(x), QuatFx::IDENTITY, Vec3Fx::ONE)
}

fn rigged(size: i32) -> RiggedMesh3d {
    let data = MeshData3d {
        positions: vec![Vec3Fx::X * Fx::from_int(size), Vec3Fx::Y, Vec3Fx::Z],
        indices: vec![0, 1, 2],
        ..MeshData3d::default()
    };
    let mesh = GeneratedMesh3d::new(data).unwrap();
    RiggedMesh3d::new(mesh, vec![SkinWeights3d::one(0); 3]).unwrap()
}

/// Four models, of which 2 was in another pose before and 3 appears at once, and then two different generated meshes.
fn crowd(now: bool) -> DrawList3d {
    let mut list = empty();
    let common = list.alloc_skin_pose(&[joint(if now { 10 } else { 0 })]);
    let other = list.alloc_skin_pose(&[joint(4)]);
    for id in 0..4 {
        let item = DrawItem3d::SkinnedMesh {
            pose: place(),
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId {
                pack: &PACK,
                index: 0,
            },
            group_mask: 1,
            skin_pose: if !now && id == 2 { other } else { common },
            morph_weights: list.alloc_morphs(&[(0, Fx::ratio(id as i32, 4))]),
            material_override: None,
            cast_shadows: true,
        };
        if now && id == 3 {
            list.push_snapped(id, item);
        } else {
            list.push(id, item);
        }
    }
    for id in 4..6 {
        let item = DrawItem3d::RiggedMesh {
            pose: place(),
            scale: Vec3Fx::ONE,
            mesh: rigged(id as i32),
            skin_pose: common,
            material: Material3d::pbr(Color::Red),
            textures: None,
            cast_shadows: false,
        };
        list.push(id, item);
    }
    list
}

/// The place of the palette of each draw, by its number.
fn palettes(frame: &Frame3d) -> Vec<u32> {
    let mut found: Vec<_> = frame
        .opaque_draws
        .iter()
        .map(|draw| match draw.kind {
            DrawKind3d::SkinnedMesh { palette_index, .. } => (draw.draw_id, palette_index),
            DrawKind3d::RiggedMesh(palette) => (draw.draw_id, palette),
            _ => panic!("nothing without bones"),
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, palette)| palette).collect()
}

#[test]
fn one_palette_for_each_way_into_a_pose() {
    let frame = build_frame_3d(&crowd(false), &crowd(true), 0.5, 1.0).unwrap();
    assert!(frame.shared_skin_palettes);
    assert_eq!(frame.skin_palettes.len(), 3);
    assert_eq!(palettes(&frame), [0, 0, 1, 2, 0, 0]);
    let x = [0, 1, 2].map(|palette| frame.skin_palettes[palette][0][0][3]);
    assert_eq!(x, [5.0, 7.0, 10.0]);
    for draw in &frame.opaque_draws {
        if let DrawKind3d::SkinnedMesh { morph_index, .. } = draw.kind {
            let morphs = &frame.morph_batches[morph_index as usize];
            assert_eq!(*morphs, [(0, draw.draw_id as f32 / 4.0)]);
        }
    }
}

/// Equal poses that were put into the list twice are not compared.
#[test]
fn poses_that_were_listed_apart_stay_apart() {
    let mut list = empty();
    for id in 0..2 {
        let item = DrawItem3d::RiggedMesh {
            pose: place(),
            scale: Vec3Fx::ONE,
            mesh: rigged(1),
            skin_pose: list.alloc_skin_pose(&[joint(3)]),
            material: Material3d::pbr(Color::Red),
            textures: None,
            cast_shadows: false,
        };
        list.push(id, item);
    }
    let frame = build_frame_3d(&list, &list, 0.5, 1.0).unwrap();
    assert!(!frame.shared_skin_palettes);
    assert_eq!(palettes(&frame), [0, 1]);
}

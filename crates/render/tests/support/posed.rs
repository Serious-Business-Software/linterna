//! A band that bones and morphs move, and pictures of it with and without what is out of view.
#![allow(dead_code)]

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::model::ModelAsset3d;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Light3dKind, Material3d, Mesh3dId, ModelPack,
    Pose3d, Projection3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::ViewStats3d;

pub const SIZE: [u32; 2] = [96, 72];

pub fn tenths(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

/// A band of ten squares from x = -2 to x = 2. Its bones take over from each other along it, the last square but one has
/// no bones, and the last names one that the shader does not have. A morph lifts the right half by 3.
pub fn band() -> Mesh3dId {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for i in 0..10u32 {
        for (dx, y) in [(0, -0.3f32), (1, -0.3), (1, 0.3), (0, 0.3)] {
            let along = (i + dx) as f32 / 10.0;
            let right = (along * 65535.0) as u32;
            let (joints, weights) = match i {
                8 => (0x0100, [0, 0]),
                9 => (0xC8C8, [65535, 0]),
                _ => (0x0100, [right << 16 | (65535 - right), 0]),
            };
            vertices.push(L3dVertexWords {
                pos: [along * 4.0 - 2.0, y, 0.0].map(f32::to_bits),
                normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
                uv0: [0; 2],
                tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
                color_rgba8: u32::MAX,
                uv1: [0; 2],
                joints_u8x4: joints,
                weights_unorm16x4: weights,
            });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|k| i * 4 + k));
    }
    let lift = (0..vertices.len()).map(|v| [0.0, if v >= 20 { 3.0f32 } else { 0.0 }, 0.0]);
    let model = ModelAsset3d {
        fingerprint: [5; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(4))),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "band".into(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: vec![0, 1],
            morph_targets: vec![MorphTargetAsset3d {
                name: "lift".into(),
                pos_deltas: lift.map(|d| d.map(f32::to_bits)).collect(),
                normal_deltas: Vec::new(),
                tangent_deltas: Vec::new(),
            }],
            default_morph_weights: vec![Fx::ZERO],
            vertices,
            indices,
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    };
    let blob: &'static [u8] = Vec::leak(model.encode_l3d());
    let pack = Box::leak(Box::new(ModelPack {
        blobs: Vec::leak(vec![blob]),
    }));
    Mesh3dId { pack, index: 0 }
}

pub fn moved(by: Vec3Fx, degrees: i32) -> Affine3 {
    let turn = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(degrees));
    Affine3::from_trs(by, turn, Vec3Fx::ONE)
}

pub struct Shot<'a> {
    pub mesh: Mesh3dId,
    pub bones: &'a [Affine3],
    pub lift: Fx,
    pub alpha_mode: AlphaMode3d,
    /// Where the camera looks, along x and y in tenths.
    pub at: [i32; 2],
}

pub fn list(shot: &Shot<'_>) -> DrawList3d {
    let mut list = DrawList3d::new();
    let [x, y] = shot.at;
    let eye = tenths(x, y, 30);
    list.set_camera(Camera3d::look_at(
        WorldPos3::from_units(eye.x, eye.y, eye.z),
        WorldPos3::from_units(eye.x, eye.y, Fx::ZERO),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(40),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(20),
        },
    ));
    list.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::from_int(-1)),
            },
            color: Color::White,
            intensity: Fx::ONE,
            shadows: true,
        },
    );
    let item = DrawItem3d::SkinnedMesh {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        mesh: shot.mesh,
        group_mask: u64::MAX,
        skin_pose: list.push_skin_pose(shot.bones),
        morph_weights: list.push_morph_weights(&[(0, shot.lift)]),
        material_override: Some(Material3d {
            alpha_mode: shot.alpha_mode,
            double_sided: true,
            ..Material3d::pbr(Color::White)
        }),
        cast_shadows: false,
    };
    list.push(2, item);
    list
}

pub fn both(cap: &mut Capturer, shot: &Shot<'_>) -> [(Vec<u8>, ViewStats3d); 2] {
    let list = list(shot);
    [false, true].map(|unseen| {
        cap.composer().d3_mut().draw_unseen(unseen);
        let picture = cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
        (picture.pixels, cap.composer().d3().view_stats())
    })
}

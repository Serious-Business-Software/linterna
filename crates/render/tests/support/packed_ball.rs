//! A large ball packed in clusters, in full, and with damaged clusters, and pictures of it.
#![allow(dead_code)]

use assets3d::{
    AuthoredForward, CLUSTER_TAG, ChunkCodec, L3d2ChunkSpec, L3dVertexWords, L3dView, ModelAsset3d,
    ModelSimData, SubmeshAsset3d, write_l3d2_container,
};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Light3dKind, Material3d, Mesh3dId, ModelPack, Pose3d,
    Projection3d, Shading3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::ViewStats3d;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub const SIZE: [u32; 2] = [240, 160];
/// The triangles of the full mesh.
pub const FULL: u64 = 12 * 42 * 42;

/// A closed ball of radius 1 with bumps, whose triangles share their corners.
fn ball() -> ModelAsset3d {
    let n = 42;
    let mut known = BTreeMap::new();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let mut vertex = |at: [i32; 3]| {
        *known.entry(at).or_insert_with(|| {
            let [x, y, z] = at.map(|v| v as f32 / n as f32 * 2.0 - 1.0);
            let long = (x * x + y * y + z * z).sqrt();
            let r = (1.0 + 0.05 * (x * 9.0).sin() * (y * 8.0).cos() * (z * 7.0).sin()) / long;
            vertices.push(L3dVertexWords {
                pos: [x * r, y * r, z * r].map(f32::to_bits),
                normal: [x / long, y / long, z / long].map(f32::to_bits),
                uv0: [0; 2],
                tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
                color_rgba8: u32::MAX,
                uv1: [0; 2],
                joints_u8x4: 0,
                weights_unorm16x4: [0; 2],
            });
            vertices.len() as u32 - 1
        })
    };
    for (axis, far) in (0..6).map(|i| (i / 2, i % 2 == 1)) {
        for (i, j) in (0..n * n).map(|c| (c % n, c / n)) {
            let [a, b, c, d] = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(di, dj)| {
                let mut at = [0; 3];
                at[axis] = if far { n } else { 0 };
                (at[(axis + 1) % 3], at[(axis + 2) % 3]) = (i + di, j + dj);
                vertex(at)
            });
            let quad = if far {
                [a, b, c, a, c, d]
            } else {
                [a, c, b, a, d, c]
            };
            indices.extend(quad);
        }
    }
    ModelAsset3d {
        fingerprint: [5; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(2))),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "ball".into(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: Vec::new(),
            vertices,
            indices,
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    }
}

/// The same pack with a first byte of its clusters that no version has.
fn damaged(pack: &[u8]) -> Vec<u8> {
    let view = L3dView::parse(pack).unwrap();
    let tags = [
        *b"SIM0",
        *b"META",
        *b"VERT",
        *b"INDX",
        *b"TEXD",
        CLUSTER_TAG,
    ];
    let mut chunks = tags.map(|tag| (tag, view.chunk_bytes(tag).unwrap().into_owned()));
    chunks[5].1[0] = 99;
    let specs = chunks.each_ref().map(|(tag, raw)| L3d2ChunkSpec {
        tag: *tag,
        codec: ChunkCodec::Raw,
        align_log2: 4,
        flags: 0,
        raw,
    });
    write_l3d2_container(view.header(), &specs).unwrap()
}

/// The ball in clusters, in full only, and with damaged clusters.
pub static BALLS: LazyLock<[Mesh3dId; 3]> = LazyLock::new(|| {
    let ball = ball();
    let cook = |lod_ratios| {
        let options = ModelPackOptions {
            lod_ratios,
            ..ModelPackOptions::default()
        };
        cook_model_to_l3d2(&ball, &options).unwrap()
    };
    let clusters = cook(None);
    let packs = [damaged(&clusters), cook(Some(vec![1.0])), clusters];
    let blobs = packs.map(|p| &*Vec::leak(p)).to_vec();
    let pack = Box::leak(Box::new(ModelPack {
        blobs: Vec::leak(blobs),
    }));
    [2, 1, 0].map(|index| Mesh3dId { pack, index })
});

pub fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

pub fn camera(eye: [i32; 3], to: [i32; 3], degrees: i32) -> Camera3d {
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(degrees),
        near: Fx::ratio(1, 100),
        far: Fx::from_int(500),
    };
    let [eye, to] = [eye, to].map(|[x, y, z]| at(x, y, z));
    Camera3d::look_at(eye, to, Vec3Fx::Y, projection)
}

fn flat(eye: [i32; 3], half_height: i32) -> Camera3d {
    let projection = Projection3d::Orthographic {
        half_height: Fx::ratio(half_height, 100),
        near: Fx::ratio(1, 100),
        far: Fx::from_int(500),
    };
    Camera3d::look_at(
        at(eye[0], eye[1], eye[2]),
        at(0, 0, 0),
        Vec3Fx::Y,
        projection,
    )
}

pub fn item(mesh: Mesh3dId, pos: WorldPos3, scale: Fx, material: Material3d) -> DrawItem3d {
    DrawItem3d::Mesh {
        pose: Pose3d {
            pos,
            rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(37)),
        },
        scale: Vec3Fx::splat(scale),
        mesh,
        submesh: None,
        material_override: Some(material),
        cast_shadows: true,
    }
}

pub fn plain(shading: Shading3d) -> Material3d {
    Material3d {
        shading,
        ..Material3d::pbr(Color::Rgba(Rgba::new(230, 230, 230, 255)))
    }
}

fn sun(list: &mut DrawList3d) {
    let kind = Light3dKind::Directional {
        direction: Vec3Fx::new(Fx::ratio(1, 2), Fx::from_int(-1), Fx::ratio(-1, 3)),
    };
    let light = DrawItem3d::Light {
        kind,
        color: Color::White,
        intensity: Fx::ONE,
        shadows: true,
    };
    list.push(1, light);
}

pub fn alone(mesh: Mesh3dId, camera: Camera3d, shading: Shading3d) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(camera);
    sun(&mut list);
    list.push(2, item(mesh, at(0, 0, 0), Fx::ONE, plain(shading)));
    list
}

pub fn draw(cap: &mut Capturer, list: &DrawList3d) -> (Vec<u8>, ViewStats3d) {
    let picture = cap.capture_3d(list, &DrawList::default(), SIZE).unwrap();
    (picture.pixels, cap.composer().d3().view_stats())
}

pub fn views() -> Vec<Camera3d> {
    let mut all = Vec::new();
    for (i, away) in [110, 125, 150, 200, 300, 500, 900, 2000, 6000]
        .into_iter()
        .enumerate()
    {
        let turn = i as i32 * 47 % 100 - 50;
        let eye = [away * turn / 60, away / 3, away];
        // Straight at it, and with it in a corner.
        all.push(camera(eye, [0, 0, 0], 60));
        all.push(camera(eye, [away / 3, -away / 4, 0], 75));
        all.push(flat(eye, away));
    }
    all
}

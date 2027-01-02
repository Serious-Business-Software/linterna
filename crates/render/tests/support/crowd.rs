//! Crowds of characters in poses that they share, or in the same poses put into the list once for each of them. The second
//! way has nothing to share, so it is another path to the same picture.
#![allow(dead_code)]

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::model::ModelAsset3d;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, GeneratedMesh3d, Light3dKind, Material3d, Mesh3dId,
    MeshData3d, ModelPack, Pose3d, Primitive3d, Projection3d, RiggedMesh3d, SkinWeights3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::ViewStats3d;

pub const SIZE: [u32; 2] = [192, 128];

/// Tenths of a unit.
pub fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

/// A standing sheet of 8 by 8 squares, `tall` tenths high, that three bones from `first` on take over from each other.
pub fn sheet(tall: i32, first: u16) -> RiggedMesh3d {
    let (mut data, mut skin) = (MeshData3d::default(), Vec::new());
    for y in 0..9 {
        for x in 0..9u32 {
            let (right, up) = (Fx::ratio(x as i32 - 4, 8), Fx::ratio(y as i32 - 4, 8));
            let tall = Fx::ratio(tall, 10);
            data.positions.push(Vec3Fx::new(right, up * tall, Fx::ZERO));
            let (bone, part) = (first + y / 4, Fx::ratio(i32::from(y % 4), 4));
            skin.push(SkinWeights3d::between(bone, bone + u16::from(y < 8), part));
            if x > 0 && y > 0 {
                let i = u32::from(y) * 9 + x;
                data.indices.extend([i - 10, i - 9, i, i, i - 1, i - 10]);
            }
        }
    }
    RiggedMesh3d::new(GeneratedMesh3d::new(data).unwrap(), skin).unwrap()
}

/// Two squares side by side, each a part with two bones of its own. A morph lifts the second by 3 units.
pub fn packed() -> Mesh3dId {
    let part = |name: &str, left: f32, bones: [u16; 2], lift: f32| {
        let corner = |(x, y, top): (f32, f32, bool)| L3dVertexWords {
            pos: [left + x, y, 0.0].map(f32::to_bits),
            normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
            uv0: [0; 2],
            tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
            color_rgba8: u32::MAX,
            uv1: [0; 2],
            joints_u8x4: u32::from(top),
            weights_unorm16x4: [65_535, 0],
        };
        let corners = [
            (0.0, -0.5, false),
            (0.6, -0.5, false),
            (0.6, 0.5, true),
            (0.0, 0.5, true),
        ];
        SubmeshAsset3d {
            name: name.into(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: bones.to_vec(),
            morph_targets: vec![MorphTargetAsset3d {
                name: "lift".into(),
                pos_deltas: vec![[0.0, lift, 0.0].map(f32::to_bits); 4],
                normal_deltas: Vec::new(),
                tangent_deltas: Vec::new(),
            }],
            default_morph_weights: vec![Fx::ZERO],
            vertices: corners.map(corner).to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
        }
    };
    let model = ModelAsset3d {
        fingerprint: [5; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(4))),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0; 2],
            colliders: Vec::new(),
        },
        submeshes: vec![
            part("left", -0.7, [0, 1], 0.0),
            part("right", 0.1, [4, 2], 3.0),
        ],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    };
    let blob: &'static [u8] = Vec::leak(model.encode_l3d());
    let blobs = Vec::leak(vec![blob]);
    let pack = Box::leak(Box::new(ModelPack { blobs }));
    Mesh3dId { pack, index: 0 }
}

/// Six bones, each of which leans and moves another way in every pose.
pub fn bones(pose: usize) -> Vec<Affine3> {
    let bone = |b: i32| {
        let wild = |step: i32, range: i32| (pose as i32 * 37 + b * step) % range - range / 2;
        let turn = QuatFx::from_axis_angle(v(2, 3, 10), Angle::from_degrees(wild(11, 50)));
        Affine3::from_trs(v(wild(5, 9), wild(3, 5), wild(7, 9)), turn, Vec3Fx::ONE)
    };
    (0..6).map(bone).collect()
}

#[derive(Clone)]
pub enum Body {
    Made(RiggedMesh3d),
    Packed(Mesh3dId),
}

#[derive(Clone)]
pub struct Actor {
    pub body: Body,
    pub pose: usize,
    /// In tenths.
    pub at: [i32; 3],
    pub degrees: i32,
    pub scale: Vec3Fx,
    pub material: Material3d,
    pub lift: Fx,
    pub casts: bool,
}

impl Actor {
    pub fn new(body: Body, pose: usize, at: [i32; 3]) -> Actor {
        Actor {
            body,
            pose,
            at,
            degrees: 0,
            scale: Vec3Fx::ONE,
            material: Material3d {
                double_sided: true,
                ..Material3d::pbr(Color::Rgba(Rgba::rgb(220, 120, 60)))
            },
            lift: Fx::ZERO,
            casts: false,
        }
    }
}

/// `count` actors in rows that fill the picture, with bodies and poses in turn.
pub fn rows(bodies: &[Body], poses: usize, count: usize) -> Vec<Actor> {
    let actor = |i: usize| {
        let (x, y) = (i as i32 % 10, i as i32 / 10);
        let mut actor = Actor::new(
            bodies[i % bodies.len()].clone(),
            i % poses,
            [x * 15 - 67, 40 - y * 20, 0],
        );
        actor.degrees = i as i32 * 13 % 70 - 35;
        actor
    };
    (0..count).map(actor).collect()
}

/// A camera 12 units in front of the middle, a wall behind and a sun with shadows.
pub fn stage() -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let eye = WorldPos3::ORIGIN.offset(v(0, 0, 120));
    list.set_camera(Camera3d::look_at(
        eye,
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        projection,
    ));
    let sun = DrawItem3d::Light {
        kind: Light3dKind::Directional {
            direction: v(-3, -4, -10),
        },
        color: Color::White,
        intensity: Fx::from_int(3),
        shadows: true,
    };
    list.push(1, sun);
    let wall = DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN.offset(v(0, 0, -30)),
            rot: QuatFx::IDENTITY,
        },
        scale: v(300, 200, 10),
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::White),
        cast_shadows: false,
    };
    list.push(2, wall);
    list
}

/// Adds the actors, numbered from 10 on. With `shared`, actors in one pose have one slice of the list.
pub fn push(list: &mut DrawList3d, actors: &[Actor], shared: bool) {
    let mut slices = std::collections::HashMap::new();
    for (id, actor) in (10..).zip(actors) {
        let mut alloc = || list.alloc_skin_pose(&bones(actor.pose));
        let skin_pose = if shared {
            *slices.entry(actor.pose).or_insert_with(alloc)
        } else {
            alloc()
        };
        let [x, y, z] = actor.at;
        let pose = Pose3d {
            pos: WorldPos3::ORIGIN.offset(v(x, y, z)),
            rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(actor.degrees)),
        };
        let (scale, cast_shadows) = (actor.scale, actor.casts);
        let item = match &actor.body {
            Body::Made(mesh) => DrawItem3d::RiggedMesh {
                pose,
                scale,
                mesh: mesh.clone(),
                skin_pose,
                material: actor.material,
                textures: None,
                cast_shadows,
            },
            Body::Packed(mesh) => DrawItem3d::SkinnedMesh {
                pose,
                scale,
                mesh: *mesh,
                group_mask: u64::MAX,
                skin_pose,
                morph_weights: list.alloc_morphs(&[(0, actor.lift)]),
                material_override: Some(actor.material),
                cast_shadows,
            },
        };
        list.push(id, item);
    }
}

pub fn scene(actors: &[Actor], shared: bool) -> DrawList3d {
    let mut list = stage();
    push(&mut list, actors, shared);
    list
}

pub fn draw(cap: &mut Capturer, list: &DrawList3d) -> (Vec<u8>, ViewStats3d) {
    let picture = cap.capture_3d(list, &DrawList::default(), SIZE).unwrap();
    (picture.pixels, cap.composer().d3().view_stats())
}

//! Meshes that a game makes while it runs: the textures they borrow, how far their shadows reach, and how many things
//! one camera can draw.

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::material::{DecodedTexture3d, MaterialAsset3d, UvTransform3d};
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, DrawSlice3d, Environment3d, GeneratedMesh3d,
    Light3dKind, Material3d, Mesh3dId, MeshData3d, ModelPack, PackedTextures3d, Pose3d,
    Primitive3d, Projection3d, RiggedMesh3d, SkinWeights3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 160];

/// The corners of a square in the plane `z = 0`, two units wide, and the texture coordinates there. The textures of the
/// second square run the other way across it.
const CORNERS: [[i32; 2]; 4] = [[-1, -1], [1, -1], [1, 1], [-1, 1]];

fn uv([x, y]: [i32; 2], mirrored: bool) -> [i32; 2] {
    let u = (x + 1) / 2;
    [if mirrored { 1 - u } else { u }, (y + 1) / 2]
}

/// A flat square around a place in the plane `z = 0`, all in tenths of a unit.
fn square([x, y]: [i32; 2], half: i32) -> MeshData3d {
    let corner = |[i, j]: [i32; 2]| {
        let (x, y) = (x + i * half, y + j * half);
        Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ZERO)
    };
    MeshData3d {
        positions: CORNERS.map(corner).to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
        ..MeshData3d::default()
    }
}

fn made(data: MeshData3d) -> GeneratedMesh3d {
    GeneratedMesh3d::new(data).unwrap()
}

/// A texture of four texels.
fn texture(texels: [[u8; 4]; 4]) -> DecodedTexture3d {
    DecodedTexture3d {
        width: 2,
        height: 2,
        rgba: texels.concat(),
    }
}

/// The square as a packed model with a colour texture and a normal map.
fn packed_square(mirrored: bool) -> Mesh3dId {
    let float = |v: i32| (v as f32).to_bits();
    let vertex = |corner: [i32; 2]| {
        let uv = uv(corner, mirrored).map(float);
        let way = if mirrored { -1 } else { 1 };
        L3dVertexWords {
            pos: [corner[0], corner[1], 0].map(float),
            normal: [0, 0, 1].map(float),
            uv0: uv,
            tangent: [way, 0, 0, way].map(float),
            color_rgba8: 0xFFFF_FFFF,
            uv1: uv,
            joints_u8x4: 0,
            weights_unorm16x4: [0, 0],
        }
    };
    let (a, b) = ([250, 120, 20, 255], [30, 90, 240, 255]);
    let (left, up) = ([60, 128, 230, 255], [128, 200, 220, 255]);
    let model = ModelAsset3d {
        fingerprint: [3; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "square".to_owned(),
            part_order: None,
            group: 0,
            material: Some(0),
            skin: None,
            bone_palette: Vec::new(),
            vertices: CORNERS.map(vertex).to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: vec![MaterialAsset3d {
            base_color: Rgba::new(255, 255, 255, 255),
            metallic: 0,
            roughness: 180,
            emissive: Rgba::new(0, 0, 0, 255),
            emissive_strength: Fx::ONE,
            alpha_mode: AlphaMode3d::Opaque,
            double_sided: false,
            unlit: false,
            uv_transform: UvTransform3d::default(),
            base_color_tex: Some(0),
            normal_tex: Some(1),
            metallic_roughness_tex: None,
            occlusion_tex: None,
            emissive_tex: None,
        }],
        textures: vec![texture([a, b, b, a]), texture([left, up, left, left])],
        skins: Vec::new(),
        clips: Vec::new(),
    };
    let blob: &'static [u8] = Vec::leak(model.encode_l3d());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack {
        blobs: Vec::leak(vec![blob]),
    }));
    Mesh3dId { pack, index: 0 }
}

fn sun(direction: Vec3Fx) -> DrawItem3d {
    DrawItem3d::Light {
        kind: Light3dKind::Directional { direction },
        color: Color::White,
        intensity: Fx::from_int(2),
        shadows: true,
    }
}

/// A camera without perspective at `eye` that looks at the origin and sees `half_height` units to each side.
fn seen_from(eye: Vec3Fx, up: Vec3Fx, half_height: i32) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Orthographic {
        half_height: Fx::from_int(half_height),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(200),
    };
    let eye = WorldPos3::ORIGIN.offset(eye);
    list.set_camera(Camera3d::look_at(eye, WorldPos3::ORIGIN, up, projection));
    list.set_environment(Environment3d {
        ambient_intensity: Fx::ratio(1, 10),
        tonemap: Tonemap3d::None,
        ..Environment3d::default()
    });
    list
}

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// How many pixels differ, and by how much at most.
fn difference(a: &RgbaImage, b: &RgbaImage) -> (usize, u8) {
    let most = |(x, y)| {
        let (a, b) = (a.pixel(x, y), b.pixel(x, y));
        (0..4).map(|k| a[k].abs_diff(b[k])).max().unwrap()
    };
    let all = (0..SIZE[1]).flat_map(|y| (0..SIZE[0]).map(move |x| (x, y)));
    let found: Vec<u8> = all.map(most).filter(|&d| d > 0).collect();
    (found.len(), found.iter().copied().max().unwrap_or(0))
}

/// One item in front of the camera, in light from the upper left.
fn front(cap: &mut Capturer, item: DrawItem3d) -> RgbaImage {
    let mut list = seen_from(
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(5)),
        Vec3Fx::Y,
        2,
    );
    let light = Vec3Fx::new(Fx::ONE, Fx::ratio(-1, 2), Fx::from_int(-1));
    list.push(1, sun(light));
    list.push(2, item);
    picture(cap, &list)
}

fn still(mesh: GeneratedMesh3d, textures: Option<PackedTextures3d>) -> DrawItem3d {
    DrawItem3d::GeneratedMesh {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(20)),
        },
        scale: Vec3Fx::ONE,
        mesh,
        material: Material3d::pbr(Color::White),
        textures,
        cast_shadows: false,
    }
}

#[test]
fn a_mesh_borrows_the_textures_of_a_packed_model() {
    let mut cap = Capturer::new().unwrap();
    for mirrored in [false, true] {
        let model = packed_square(mirrored);
        let packed = DrawItem3d::Mesh {
            pose: Pose3d {
                pos: WorldPos3::ORIGIN,
                rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(20)),
            },
            scale: Vec3Fx::ONE,
            mesh: model,
            submesh: None,
            material_override: Some(Material3d::pbr(Color::White)),
            cast_shadows: false,
        };
        let packed = front(&mut cap, packed);
        let uvs = CORNERS.map(|corner| {
            let [u, v] = uv(corner, mirrored);
            Vec2Fx::new(Fx::from_int(u), Fx::from_int(v))
        });
        let mesh = made(MeshData3d {
            uvs: uvs.to_vec(),
            ..square([0, 0], 10)
        });
        let mut now = |textures| front(&mut cap, still(mesh.clone(), textures));
        let bare = now(None);
        let textured = now(Some(PackedTextures3d { model, submesh: 0 }));
        assert!(difference(&packed, &bare).0 > 3000, "the textures are seen");
        // The way across the textures is worked out here, and written down in the pack.
        let (_, most) = difference(&packed, &textured);
        assert!(most <= 1, "{mirrored}: {most}");
        // One with a skeleton borrows them too.
        let DrawItem3d::GeneratedMesh { pose, .. } = still(mesh.clone(), None) else {
            panic!("a generated mesh")
        };
        let rigged = front(
            &mut cap,
            DrawItem3d::RiggedMesh {
                pose,
                scale: Vec3Fx::ONE,
                mesh: RiggedMesh3d::new(mesh.clone(), vec![SkinWeights3d::one(0); 4]).unwrap(),
                skin_pose: DrawSlice3d::default(),
                material: Material3d::pbr(Color::White),
                textures: Some(PackedTextures3d { model, submesh: 0 }),
                cast_shadows: false,
            },
        );
        assert_eq!(difference(&textured, &rigged), (0, 0));
        let mut now = |textures| front(&mut cap, still(mesh.clone(), textures));
        // The mesh is still there when the pack has no such model or part.
        for (index, submesh) in [(9, 0), (0, 9)] {
            let model = Mesh3dId { index, ..model };
            let absent = now(Some(PackedTextures3d { model, submesh }));
            assert_eq!(difference(&bare, &absent), (0, 0));
        }
    }
}

/// The floor just inside and just outside the shadow of a level square. `half` is its size and `aside` how far from the
/// origin its own numbers put it, both in tenths of a unit.
fn shadow_of(cap: &mut Capturer, half: i32, aside: i32) -> [[u8; 4]; 2] {
    let back = Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-1));
    let mut list = seen_from(Vec3Fx::new(Fx::ZERO, Fx::from_int(5), Fx::ZERO), back, 30);
    list.push(1, sun(Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::ZERO)));
    list.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::ORIGIN,
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(60), Fx::ratio(1, 5), Fx::from_int(60)),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::White),
            cast_shadows: false,
        },
    );
    let mut data = square([aside, 0], half);
    for p in &mut data.positions {
        // It lies level above the camera, with its front to the sun: like packed models, only that side casts a shadow.
        *p = Vec3Fx::new(p.x, Fx::from_int(10), -p.y);
    }
    let pose = Pose3d {
        pos: WorldPos3::from_units(Fx::ratio(-aside, 10), Fx::ZERO, Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let level = DrawItem3d::GeneratedMesh {
        pose,
        scale: Vec3Fx::ONE,
        mesh: made(data),
        material: Material3d::pbr(Color::White),
        textures: None,
        cast_shadows: true,
    };
    list.push(3, level);
    let image = picture(cap, &list);
    // Near the corner, on the way to it from the middle.
    let pixel = |tenths: i32| 80 + (tenths * 160 / 600) as u32;
    [half - 15, half + 15].map(|d| image.pixel(pixel(d), pixel(d)))
}

#[test]
fn a_wide_mesh_and_one_far_from_its_own_middle_cast_whole_shadows() {
    let mut cap = Capturer::new().unwrap();
    for (half, aside) in [(200, 0), (50, 3000)] {
        let [dark, lit] = shadow_of(&mut cap, half, aside);
        assert!(
            u32::from(dark[0]) * 2 < u32::from(lit[0]),
            "{half} {aside}: {dark:?} {lit:?}"
        );
    }
}

#[test]
fn the_room_for_draws_grows_to_what_the_device_allows() {
    let room = |needed| render::d3::draw_room(needed, 256 * 1000);
    assert_eq!((room(3), room(513), room(1000)), (4, 1000, 1000));
    let refused = std::panic::catch_unwind(|| render::d3::draw_room(1001, 256 * 1000));
    let message = *refused.unwrap_err().downcast::<String>().unwrap();
    assert_eq!(
        message,
        "1001 things to draw in 3D for one camera, and this device takes at most 1000"
    );
}

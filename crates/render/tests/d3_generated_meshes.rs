//! Meshes that a game makes while it runs look exactly like packed models of the same shape, under every kind of light
//! and beside everything else that a scene holds.

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DebugLine3d, DrawItem3d, DrawList3d, Environment3d, Fog3d,
    GeneratedMesh3d, Light3dKind, Material3d, Mesh3dId, MeshData3d, ModelPack, Pose3d, Primitive3d,
    Projection3d, Shading3d, SplatCloud3dId, SplatPack,
};
use game::render::Viewport;
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::gpu::Gpu;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 120];

/// A corner of the cube: where it is, which way it faces, its texture coordinates, and its colour.
type Corner = ([i32; 3], [i32; 3], [i32; 2], [u8; 4]);

/// For each face of a cube two units wide, its normal and the way its textures run.
const FACES: [[[i32; 3]; 2]; 6] = [
    [[1, 0, 0], [0, 1, 0]],
    [[-1, 0, 0], [0, 1, 0]],
    [[0, 1, 0], [0, 0, 1]],
    [[0, -1, 0], [0, 0, 1]],
    [[0, 0, 1], [1, 0, 0]],
    [[0, 0, -1], [1, 0, 0]],
];

fn cube() -> (Vec<Corner>, Vec<u32>) {
    let mut corners = Vec::new();
    let mut indices = Vec::new();
    for [n, t] in FACES {
        let b = [
            n[1] * t[2] - n[2] * t[1],
            n[2] * t[0] - n[0] * t[2],
            n[0] * t[1] - n[1] * t[0],
        ];
        let first = corners.len() as u32;
        for [u, v] in [[-1, -1], [1, -1], [1, 1], [-1, 1]] {
            let place = [0, 1, 2].map(|k| n[k] + t[k] * u + b[k] * v);
            let color = place.map(|p| if p > 0 { 255 } else { 0 });
            let color = [color[0], 255, color[2], 255];
            corners.push((place, n, [(u + 1) / 2, (v + 1) / 2], color));
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    (corners, indices)
}

fn vec3([x, y, z]: [i32; 3]) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn generated_cube() -> GeneratedMesh3d {
    let (corners, indices) = cube();
    GeneratedMesh3d::new(MeshData3d {
        positions: corners.iter().map(|c| vec3(c.0)).collect(),
        normals: corners.iter().map(|c| vec3(c.1)).collect(),
        colors: corners
            .iter()
            .map(|c| Rgba::new(c.3[0], c.3[1], c.3[2], c.3[3]))
            .collect(),
        uvs: corners
            .iter()
            .map(|c| Vec2Fx::new(Fx::from_int(c.2[0]), Fx::from_int(c.2[1])))
            .collect(),
        indices,
    })
    .unwrap()
}

/// The same cube as a packed model, with colours in linear light as packs have them. All of its colours are 0 or 255,
/// where the two are equal.
fn packed_cube() -> Mesh3dId {
    let (corners, indices) = cube();
    let words = |v: [i32; 3]| v.map(|n| (n as f32).to_bits());
    let vertex = |(i, c): (usize, &Corner)| {
        let t = FACES[i / 4][1].map(|n| n as f32);
        let uv = c.2.map(|n| (n as f32).to_bits());
        L3dVertexWords {
            pos: words(c.0),
            normal: words(c.1),
            uv0: uv,
            tangent: [t[0], t[1], t[2], 1.0].map(f32::to_bits),
            color_rgba8: u32::from_le_bytes(c.3),
            uv1: uv,
            joints_u8x4: 0,
            weights_unorm16x4: [0, 0],
        }
    };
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
            name: "cube".to_owned(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: Vec::new(),
            vertices: corners.iter().enumerate().map(vertex).collect(),
            indices,
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    };
    let blob: &'static [u8] = Vec::leak(model.encode_l3d());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack {
        blobs: Vec::leak(vec![blob]),
    }));
    Mesh3dId { pack, index: 0 }
}

/// How each of the cubes of a scene is drawn.
#[derive(Clone, Copy)]
enum Made {
    Packed(Mesh3dId),
    /// While the game runs.
    Now,
}

fn put(list: &mut DrawList3d, made: Made, mesh: &GeneratedMesh3d, x: i32, material: Material3d) {
    let pose = Pose3d {
        pos: at(x, 0, 0),
        rot: QuatFx::from_axis_angle(vec3([1, 2, 0]), Angle::from_degrees(40 + x)),
    };
    let scale = Vec3Fx::new(Fx::ONE, Fx::ratio(3, 2), Fx::ratio(1, 2));
    list.push(
        10,
        match made {
            Made::Packed(mesh) => DrawItem3d::Mesh {
                pose,
                scale,
                mesh,
                submesh: None,
                material_override: Some(material),
                cast_shadows: true,
            },
            Made::Now => DrawItem3d::GeneratedMesh {
                pose,
                scale,
                mesh: mesh.clone(),
                material,
                textures: None,
                cast_shadows: true,
            },
        },
    );
}

/// A place in tenths of a unit.
fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

fn camera(eye: WorldPos3) -> Camera3d {
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    Camera3d::look_at(eye, WorldPos3::ORIGIN, Vec3Fx::Y, projection)
}

fn light(kind: Light3dKind, color: Color) -> DrawItem3d {
    DrawItem3d::Light {
        kind,
        color,
        intensity: Fx::from_int(3),
        shadows: true,
    }
}

/// A floor below the cubes, a sun, and a camera.
fn stage() -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(camera(at(20, 50, 90)));
    list.set_environment(Environment3d::default());
    let direction = Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 2));
    list.push(
        1,
        light(Light3dKind::Directional { direction }, Color::White),
    );
    list.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: at(0, -20, 0),
                rot: QuatFx::IDENTITY,
            },
            scale: vec3([12, 1, 12]),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::White),
            cast_shadows: true,
        },
    );
    list
}

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// How many pixels differ, and by how much at most.
fn difference(a: &RgbaImage, b: &RgbaImage) -> (usize, u8) {
    let all = (0..SIZE[1]).flat_map(|y| (0..SIZE[0]).map(move |x| (x, y)));
    let most = |(x, y)| {
        let (a, b) = (a.pixel(x, y), b.pixel(x, y));
        (0..4).map(|k| a[k].abs_diff(b[k])).max().unwrap()
    };
    let found: Vec<u8> = all.map(most).filter(|&d| d > 0).collect();
    (found.len(), found.iter().copied().max().unwrap_or(0))
}

/// Draws a scene without the cubes, with packed ones and with generated ones. The last two must be the same picture.
fn compare(cap: &mut Capturer, name: &str, scene: impl Fn(Option<Made>) -> DrawList3d) {
    let model = packed_cube();
    let empty = picture(cap, &scene(None));
    let packed = picture(cap, &scene(Some(Made::Packed(model))));
    let now = picture(cap, &scene(Some(Made::Now)));
    let (seen, _) = difference(&empty, &packed);
    assert!(seen > 500, "{name}: the cubes are in the picture: {seen}");
    assert_eq!(difference(&packed, &now), (0, 0), "{name}");
}

fn plain(color: Color) -> Material3d {
    Material3d::pbr(color)
}

#[test]
fn a_mesh_is_lit_and_shadowed_like_a_packed_one() {
    let mut cap = Capturer::new().unwrap();
    let mesh = generated_cube();
    let ways = [Shading3d::Pbr, Shading3d::Toon, Shading3d::Unlit];
    for shading in ways {
        compare(&mut cap, &format!("{shading:?}"), |made| {
            let mut list = stage();
            let material = Material3d {
                shading,
                metallic: 90,
                emissive: Rgba::new(20, 0, 40, 255),
                ..plain(Color::White)
            };
            if let Some(made) = made {
                put(&mut list, made, &mesh, 0, material);
            }
            list
        });
    }
    compare(&mut cap, "point and spot light", |made| {
        let mut list = stage();
        let (pos, range) = (at(-30, 30, 10), Fx::from_int(12));
        list.push(3, light(Light3dKind::Point { pos, range }, Color::Red));
        let spot = Light3dKind::Spot {
            pos: at(30, 40, 20),
            direction: vec3([-3, -4, -2]),
            range,
            inner_cone: Angle::from_degrees(15),
            outer_cone: Angle::from_degrees(30),
        };
        list.push(4, light(spot, Color::Green));
        if let Some(made) = made {
            put(&mut list, made, &mesh, 0, plain(Color::White));
        }
        list
    });
}

#[test]
fn fog_and_see_through_materials_are_the_same() {
    let mut cap = Capturer::new().unwrap();
    let mesh = generated_cube();
    let glass = Color::Rgba(Rgba::new(255, 200, 200, 120));
    let modes = [
        (AlphaMode3d::Opaque, plain(Color::White)),
        (AlphaMode3d::Blend, plain(glass)),
        (AlphaMode3d::Mask { cutoff: 100 }, plain(glass)),
    ];
    for (alpha_mode, material) in modes {
        compare(&mut cap, &format!("{alpha_mode:?}"), |made| {
            let mut list = stage();
            list.set_environment(Environment3d {
                fog: Some(Fog3d {
                    color: Color::Blue,
                    density: Fx::ratio(1, 10),
                    start_dist: Fx::ONE,
                    height_falloff: Fx::ZERO,
                }),
                ..Environment3d::default()
            });
            let material = Material3d {
                alpha_mode,
                double_sided: true,
                ..material
            };
            if let Some(made) = made {
                put(&mut list, made, &mesh, 0, material);
                put(&mut list, made, &mesh, 25, material);
            }
            list
        });
    }
}

/// A flat square of splats that stands in the middle of the scene.
fn cloud() -> DrawItem3d {
    let splat = |i: usize| Splat3d {
        place: [
            (14.0 + (i % 20) as f32 * 0.2) * 1024.0,
            (14.0 + (i / 20) as f32 * 0.2) * 1024.0,
            16.0 * 1024.0,
        ]
        .map(|v| v as u16),
        left_out: 3,
        turn: [128; 3],
        size: [130; 3],
        color: [240, 200, 30, 200],
    };
    let asset = SplatCloudAsset3d {
        blocks: vec![
            SplatBlock3d {
                origin: [(-16.0f32).to_bits(); 3],
                step: (1.0f32 / 1024.0).to_bits(),
            };
            400usize.div_ceil(SPLATS_IN_BLOCK)
        ],
        splats: (0..400).map(splat).collect(),
    };
    let blob: &'static [u8] = Vec::leak(asset.encode().unwrap());
    let pack = Box::leak(Box::new(SplatPack {
        blobs: Vec::leak(vec![blob]),
        bounds: &[[[-131_072; 3], [131_072; 3]]],
    }));
    DrawItem3d::SplatCloud {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        cloud: SplatCloud3dId { pack, index: 0 },
        tint: Color::White,
        cast_shadows: true,
    }
}

/// Four cameras, splats, lines, and both an opaque and a see-through cube.
fn busy_scene(made: Option<Made>, mesh: &GeneratedMesh3d, cloud: &DrawItem3d) -> DrawList3d {
    let mut list = stage();
    let eyes = [
        at(20, 50, 90),
        at(-90, 30, 0),
        at(0, 90, 20),
        at(50, 10, -70),
    ];
    for (i, eye) in eyes.into_iter().enumerate() {
        let half = |odd: usize| if odd == 1 { Fx::ratio(1, 2) } else { Fx::ZERO };
        let camera = Camera3d {
            viewport: Viewport {
                x: half(i % 2),
                y: half(i / 2),
                w: Fx::ratio(1, 2),
                h: Fx::ratio(1, 2),
            },
            ..camera(eye)
        };
        if i == 0 {
            list.set_camera(camera);
        } else {
            list.add_camera(camera);
        }
    }
    list.push(5, cloud.clone());
    for xray in [false, true] {
        list.push_debug_line(
            6,
            DebugLine3d {
                from: at(-40, 5, 5 * i32::from(xray)),
                to: at(40, 5, 5),
                color: Color::Green,
                xray,
            },
        );
    }
    if let Some(made) = made {
        put(&mut list, made, mesh, -12, plain(Color::White));
        let glass = Material3d {
            alpha_mode: AlphaMode3d::Blend,
            ..plain(Color::Rgba(Rgba::new(255, 255, 255, 120)))
        };
        put(&mut list, made, mesh, 12, glass);
    }
    list
}

#[test]
fn splats_lines_and_split_screens_meet_a_mesh_like_a_packed_one() {
    let mut cap = Capturer::new().unwrap();
    let (mesh, cloud) = (generated_cube(), cloud());
    compare(&mut cap, "four cameras", |made| {
        busy_scene(made, &mesh, &cloud)
    });
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn meshes_draw_with_opengl_es() {
    let gpu = match Gpu::new_gles() {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("meshes_draw_with_opengl_es: skipped: {e:#}");
            return;
        }
    };
    let mut cap = Capturer::with_gpu(gpu);
    let (mesh, cloud) = (generated_cube(), cloud());
    compare(&mut cap, "OpenGL ES", |made| {
        busy_scene(made, &mesh, &cloud)
    });
}

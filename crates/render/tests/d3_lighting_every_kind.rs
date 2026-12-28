//! With light between surfaces on, every kind of thing is still drawn, in the same order of depth, and the kinds that do
//! not take it look as they did.

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, BillboardMode, Camera3d, DebugLine3d, DrawItem3d, DrawList3d, Environment3d,
    Fog3d, GeneratedMesh3d, HeightFieldSpec, Light3dKind, Lighting3d, Material3d, Mesh3dId,
    MeshData3d, ModelPack, ParticleBlend3d, ParticleCloud3d, ParticleDraw3d, ParticleLook3d,
    Pose3d, Primitive3d, Projection3d, Shading3d, Sky3d, SplatCloud3dId, SplatPack,
    TileExtrusionSpec,
};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawList, Rgba};
use render::capture::{CapturePass3d, Capturer};
use render::gpu::Gpu;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [240, 160];
const GREEN: Rgba = Rgba::new(20, 230, 40, 255);

/// A place in tenths of a unit.
fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

fn pose(x: i32, y: i32) -> Pose3d {
    Pose3d {
        pos: at(x, y, 0),
        rot: QuatFx::IDENTITY,
    }
}

/// A white square of 1.6 units, on one bone or on none.
fn square(bones: Vec<u16>) -> Mesh3dId {
    let corner = |[x, y]: [f32; 2]| L3dVertexWords {
        pos: [x, y, 0.0].map(f32::to_bits),
        normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
        uv0: [0; 2],
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: u32::MAX,
        uv1: [0; 2],
        joints_u8x4: 0,
        weights_unorm16x4: [65535, 0],
    };
    let model = ModelAsset3d {
        fingerprint: [9; 32],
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
            material: None,
            skin: None,
            bone_palette: bones,
            vertices: [[-0.8, -0.8], [0.8, -0.8], [0.8, 0.8], [-0.8, 0.8]]
                .map(corner)
                .to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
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

/// An atlas with one white sprite.
fn white() -> &'static Atlas {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 4, 4);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[255; 64]).unwrap();
    drop(writer);
    let page: &'static [u8] = Vec::leak(png);
    Box::leak(Box::new(Atlas {
        pages: Vec::leak(vec![page]),
        rects: Vec::leak(vec![AtlasRect::new(0, 0, 0, 4, 4)]),
        sprites: Vec::leak(vec![AtlasSprite::new("white", 0, 1)]),
    }))
}

/// A flat square of splats, 1.6 units wide.
fn cloud(pose: Pose3d) -> DrawItem3d {
    let splat = |i: usize| Splat3d {
        place: [
            (15.2 + (i % 20) as f32 * 0.08) * 1024.0,
            (15.2 + (i / 20) as f32 * 0.08) * 1024.0,
            16.0 * 1024.0,
        ]
        .map(|v| v as u16),
        left_out: 3,
        turn: [128; 3],
        size: [130; 3],
        color: [30, 230, 40, 255],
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
        pose,
        scale: Vec3Fx::ONE,
        cloud: SplatCloud3dId { pack, index: 0 },
        tint: Color::White,
        cast_shadows: true,
    }
}

fn green() -> Material3d {
    Material3d::pbr(Color::Rgba(GREEN))
}

fn glass() -> Material3d {
    Material3d {
        alpha_mode: AlphaMode3d::Blend,
        ..Material3d::pbr(Color::Rgba(Rgba::new(20, 230, 40, 190)))
    }
}

fn cut_out() -> Material3d {
    Material3d {
        alpha_mode: AlphaMode3d::Mask { cutoff: 100 },
        ..green()
    }
}

fn solid(pose: Pose3d, [w, h, d]: [i32; 3], material: Material3d) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose,
        scale: Vec3Fx::new(Fx::ratio(w, 10), Fx::ratio(h, 10), Fx::ratio(d, 10)),
        shape: Primitive3d::Box,
        material,
        cast_shadows: true,
    }
}

/// The names of the things in the scene, in the order of `Things::push`.
const KINDS: [&str; 16] = [
    "primitive",
    "see-through primitive",
    "unlit primitive",
    "packed model",
    "cut out model",
    "see-through model",
    "skinned model",
    "generated mesh",
    "height field",
    "tile extrusion",
    "cut out billboard",
    "blended billboard",
    "particle",
    "splats",
    "line",
    "line over everything",
];

struct Things {
    model: Mesh3dId,
    skin: Mesh3dId,
    atlas: &'static Atlas,
    mesh: GeneratedMesh3d,
    splats: DrawItem3d,
}

/// Where a thing stands, in tenths of a unit: four rows of four.
fn place(i: usize) -> [i32; 2] {
    [i as i32 % 4 * 26 - 39, 27 - i as i32 / 4 * 18]
}

impl Things {
    fn new() -> Things {
        let corner = |x, y| Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ZERO);
        let [x, y] = place(13);
        Things {
            model: square(Vec::new()),
            skin: square(vec![0]),
            atlas: white(),
            mesh: GeneratedMesh3d::new(MeshData3d {
                positions: vec![corner(-8, -8), corner(8, -8), corner(8, 8), corner(-8, 8)],
                indices: vec![0, 1, 2, 0, 2, 3],
                ..MeshData3d::default()
            })
            .unwrap(),
            splats: cloud(pose(x, y)),
        }
    }

    fn push(&self, list: &mut DrawList3d, i: usize) {
        let [x, y] = place(i);
        let (here, id) = (pose(x, y), 10 + i as u32);
        let model = |material| DrawItem3d::Mesh {
            pose: here,
            scale: Vec3Fx::ONE,
            mesh: self.model,
            submesh: None,
            material_override: Some(material),
            cast_shadows: true,
        };
        let billboard = |alpha_mode| DrawItem3d::Billboard {
            pos: here.pos,
            size: Vec2Fx::new(Fx::ratio(16, 10), Fx::ratio(16, 10)),
            mode: BillboardMode::Spherical,
            sprite: self.atlas.sprite("white").unwrap(),
            frame: 0,
            tint: Color::Rgba(GREEN),
            alpha_mode,
            cast_shadows: false,
        };
        let line = |xray| DebugLine3d {
            from: at(x - 8, y + 6, 0),
            to: at(x + 8, y + 5, if xray { -20 } else { 0 }),
            color: Color::Rgba(GREEN),
            xray,
        };
        let item = match i {
            0 => solid(here, [16, 16, 4], green()),
            1 => solid(here, [16, 16, 4], glass()),
            2 => solid(
                here,
                [16, 16, 4],
                Material3d {
                    shading: Shading3d::Unlit,
                    ..green()
                },
            ),
            3 => model(green()),
            4 => model(cut_out()),
            5 => model(glass()),
            6 => DrawItem3d::SkinnedMesh {
                pose: here,
                scale: Vec3Fx::ONE,
                mesh: self.skin,
                group_mask: u64::MAX,
                skin_pose: list.push_skin_pose(&[Affine3::IDENTITY]),
                morph_weights: list.push_morph_weights(&[]),
                material_override: Some(green()),
                cast_shadows: true,
            },
            7 => DrawItem3d::GeneratedMesh {
                pose: here,
                scale: Vec3Fx::ONE,
                mesh: self.mesh.clone(),
                material: green(),
                textures: None,
                cast_shadows: true,
            },
            8 => DrawItem3d::HeightField {
                spec: HeightFieldSpec {
                    revision: 1,
                    origin: at(x - 8, y - 8, -4),
                    cols: 3,
                    rows: 3,
                    cell_size: Fx::ratio(8, 10),
                    heights: [6, 6, 6, 3, 3, 3, 0, 0, 0]
                        .map(|h| Fx::ratio(h, 5))
                        .to_vec(),
                    material: green(),
                },
                cast_shadows: true,
            },
            9 => DrawItem3d::TileExtrusion {
                spec: TileExtrusionSpec {
                    revision: 1,
                    origin: at(x - 8, y - 8, -4),
                    cols: 2,
                    rows: 1,
                    cell_size: Fx::ratio(8, 10),
                    step_height: Fx::ratio(4, 10),
                    heights: vec![3, 4],
                    materials: vec![green()],
                    cell_materials: vec![0, 0],
                },
                cast_shadows: true,
            },
            10 => billboard(AlphaMode3d::Mask { cutoff: 128 }),
            11 => billboard(AlphaMode3d::Blend),
            12 => DrawItem3d::Particles {
                cloud: ParticleCloud3d {
                    origin: here.pos,
                    stamp: 0,
                    look: ParticleLook3d::Soft,
                    sprite: None,
                    stretch: Fx::ONE,
                    blend: ParticleBlend3d::Alpha,
                    lit: true,
                    glow: Fx::ONE,
                    soft_floor: None,
                    particles: vec![ParticleDraw3d {
                        serial: 0,
                        offset: Vec3Fx::ZERO,
                        velocity: Vec3Fx::ZERO,
                        width: Fx::ratio(16, 10),
                        angle: Angle(0),
                        color: GREEN,
                        frame: 0,
                        born: None,
                    }],
                },
            },
            13 => self.splats.clone(),
            _ => return list.push_debug_line(id, line(i == 15)),
        };
        list.push(id, item);
    }

    /// Sixteen things before a white wall and an open sky. A grey bar stands before the lower part of each row.
    fn scene(&self, without: Option<usize>, lighting: Option<Lighting3d>) -> DrawList3d {
        let mut list = DrawList3d::new();
        list.set_camera(Camera3d::look_at(
            at(0, 0, 120),
            WorldPos3::ORIGIN,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(50),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(60),
            },
        ));
        list.set_environment(Environment3d {
            sky: Sky3d::Solid(Color::Rgba(Rgba::new(90, 120, 200, 255))),
            ambient_intensity: Fx::ratio(1, 2),
            fog: Some(Fog3d {
                color: Color::Rgba(Rgba::new(90, 120, 200, 255)),
                density: Fx::ratio(1, 60),
                start_dist: Fx::from_int(8),
                height_falloff: Fx::ZERO,
            }),
            ..Environment3d::default()
        });
        let sun = Vec3Fx::new(Fx::ratio(-2, 10), Fx::ratio(-3, 10), Fx::from_int(-1));
        for kind in [
            Light3dKind::Directional { direction: sun },
            Light3dKind::Point {
                pos: at(0, 0, 40),
                range: Fx::from_int(9),
            },
        ] {
            list.push(
                1,
                DrawItem3d::Light {
                    kind,
                    color: Color::White,
                    intensity: Fx::ratio(3, 2),
                    shadows: true,
                },
            );
        }
        let grey = Material3d::pbr(Color::Rgba(Rgba::new(120, 120, 120, 255)));
        let mut wall = pose(0, 0);
        wall.pos = at(0, 0, -12);
        list.push(2, solid(wall, [110, 80, 4], Material3d::pbr(Color::White)));
        for row in 0..4 {
            let mut bar = pose(0, 27 - row * 18 - 6);
            bar.pos = at(0, 27 - row * 18 - 7, 10);
            list.push(3, solid(bar, [110, 5, 2], grey));
        }
        (0..KINDS.len())
            .filter(|&i| Some(i) != without)
            .for_each(|i| self.push(&mut list, i));
        if let Some(lighting) = lighting {
            list.set_lighting(lighting);
        }
        list
    }
}

fn draw(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// The most that any channel of a pixel differs by.
fn differ(a: &RgbaImage, b: &RgbaImage) -> Vec<u8> {
    let (a, b) = (a.pixels.chunks_exact(4), b.pixels.chunks_exact(4));
    a.zip(b)
        .map(|(a, b)| (0..4).map(|c| a[c].abs_diff(b[c])).max().unwrap())
        .collect()
}

/// Takes each thing out in turn. What that changes in the ordinary picture is where the thing is seen, past the bar and
/// before the wall. It must be seen in just those places with the light setting too.
fn all_kinds_are_seen(cap: &mut Capturer) {
    let things = Things::new();
    let on = Some(Lighting3d::default());
    let [off_all, on_all] = [None, on].map(|l| draw(cap, &things.scene(None, l)));
    for (i, name) in KINDS.iter().enumerate() {
        let off = differ(&off_all, &draw(cap, &things.scene(Some(i), None)));
        let on = differ(&on_all, &draw(cap, &things.scene(Some(i), on)));
        let seen: Vec<usize> = (0..off.len()).filter(|&p| off[p] > 40).collect();
        assert!(
            seen.len() > if i < 14 { 100 } else { 8 },
            "{name}: {}",
            seen.len()
        );
        let missing = seen.iter().filter(|&&p| on[p] <= 20).count();
        assert_eq!(missing, 0, "{name}: gone from {missing} of {}", seen.len());
        let through = (0..off.len()).filter(|&p| on[p] > 60 && off[p] < 4).count();
        assert_eq!(
            through, 0,
            "{name}: seen through something in {through} places"
        );
    }
}

#[test]
fn every_kind_is_drawn_where_it_was() {
    all_kinds_are_seen(&mut Capturer::new().unwrap());
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn every_kind_is_drawn_with_opengl_es() {
    match Gpu::new_gles() {
        Ok(gpu) => all_kinds_are_seen(&mut Capturer::with_gpu(gpu)),
        Err(e) => eprintln!("every_kind_is_drawn_with_opengl_es: skipped: {e:#}"),
    }
}

#[test]
fn the_kinds_that_take_no_such_light_look_as_before() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let [off, on] = [None, Some(Lighting3d::default())].map(|lighting| {
        let mut list = things.scene(None, lighting);
        let glass = solid(pose(0, -60), [20, 4, 2], glass());
        list.push(40, glass);
        draw(&mut cap, &list)
    });
    let change = differ(&off, &on);
    // The camera is 12 units away and sees 11.2 units in 160 pixels.
    let pixel = |[x, y]: [i32; 2]| {
        let to = |half: i32, v: i32| (half * 100 + v * 143) / 100;
        (to(80, -y) * 240 + to(120, x)) as usize
    };
    for i in [2, 1, 5, 10, 11, 12, 13] {
        let [x, y] = place(i);
        let most = change[pixel([x, y + 3])];
        assert!(most <= 3, "{}: {most}", KINDS[i]);
    }
    for sky in [[-78, 50], [78, 50], [-78, -50], [0, 52]] {
        assert_eq!(change[pixel(sky)], 0, "the sky at {sky:?}");
    }
    assert!(change.iter().any(|&c| c > 8), "nothing takes the light");
}

#[test]
fn the_diagnostic_pictures_do_not_change() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    for pass in [
        CapturePass3d::Depth,
        CapturePass3d::WorldNormal,
        CapturePass3d::ObjectId,
        CapturePass3d::Wireframe,
    ] {
        let [off, on] = [None, Some(Lighting3d::default())].map(|lighting| {
            let list = things.scene(None, lighting);
            cap.capture_pass_3d(&list, &DrawList::default(), SIZE, pass)
                .unwrap()
        });
        assert_eq!(off.pixels, on.pixels, "{pass:?}");
    }
}

#[test]
fn a_picture_without_the_setting_is_the_same_after_one_with_it() {
    let things = Things::new();
    let mut cap = Capturer::new().unwrap();
    let list = things.scene(None, None);
    let before = draw(&mut cap, &list);
    draw(&mut cap, &things.scene(None, Some(Lighting3d::default())));
    assert_eq!(draw(&mut cap, &list).pixels, before.pixels);
}

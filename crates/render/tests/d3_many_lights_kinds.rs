//! With the light setting, skinned models, billboards and lit particles use every light too, and too many lights are
//! reported once.

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{
    AlphaMode3d, BillboardMode, Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind,
    Lighting3d, Mesh3dId, ModelPack, ParticleBlend3d, ParticleCloud3d, ParticleDraw3d,
    ParticleLook3d, Pose3d, Projection3d, Sky3d,
};
use game::render::RenderPlan;
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawList, Rgba, View};
use render::capture::Capturer;
use render::d3::Renderer3d;
use render::gpu::Gpu;
use render::readback::RgbaImage;
use render_core::game_frame::GameFrame;

const SIZE: [u32; 2] = [192, 108];
const WHITE: Rgba = Rgba::new(255, 255, 255, 255);

/// A place in tenths of a unit.
fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

/// A white square of 1.6 units that hangs on one bone.
fn skinned_square() -> Mesh3dId {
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
            bone_palette: vec![0],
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

fn light(x: i32) -> DrawItem3d {
    DrawItem3d::Light {
        kind: Light3dKind::Point {
            pos: at(x, 0, 25),
            range: Fx::from_int(6),
        },
        color: Color::White,
        intensity: Fx::from_int(30),
        shadows: false,
    }
}

/// Four rows of twenty in the dark: skinned squares, billboards with cut edges, blended billboards and particles, with a
/// light in front of each of the first `lights` columns.
fn rows(mesh: Mesh3dId, atlas: &'static Atlas, lights: i32) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(
        at(0, 0, 250),
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(50),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ambient_intensity: Fx::ZERO,
        ..Environment3d::default()
    });
    let skin_pose = list.push_skin_pose(&[Affine3::IDENTITY]);
    let morph_weights = list.push_morph_weights(&[]);
    for column in 0..20 {
        let x = column * 20 - 190;
        list.push(
            1,
            DrawItem3d::SkinnedMesh {
                pose: Pose3d {
                    pos: at(x, 30, 0),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                mesh,
                group_mask: u64::MAX,
                skin_pose,
                morph_weights,
                material_override: None,
                cast_shadows: false,
            },
        );
        for (y, alpha_mode) in [
            (10, AlphaMode3d::Mask { cutoff: 128 }),
            (-10, AlphaMode3d::Blend),
        ] {
            list.push(
                1,
                DrawItem3d::Billboard {
                    pos: at(x, y, 0),
                    size: Vec2Fx::new(Fx::ratio(3, 2), Fx::ratio(3, 2)),
                    mode: BillboardMode::Spherical,
                    sprite: atlas.sprite("white").unwrap(),
                    frame: 0,
                    tint: Color::White,
                    alpha_mode,
                    cast_shadows: false,
                },
            );
        }
        let cloud = ParticleCloud3d {
            origin: at(x, -30, 0),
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
                width: Fx::ratio(3, 2),
                angle: Angle(0),
                color: WHITE,
                frame: 0,
                born: None,
            }],
        };
        list.push(1, DrawItem3d::Particles { cloud });
    }
    for column in 0..lights {
        list.push(2, light(column * 20 - 190));
    }
    list
}

fn draw(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// The middle of the thing in a column of one of the four rows. A unit is 4.63 pixels.
fn middle(img: &RgbaImage, column: i32, row: i32) -> u8 {
    let place = |half: i32, tenths: i32| (half * 100 + tenths * 46 + 50) / 100;
    img.pixel(
        place(96, column * 20 - 190) as u32,
        place(54, row * 20 - 30) as u32,
    )[1]
}

#[test]
fn every_light_shines_on_skinned_models_billboards_and_particles() {
    let mut cap = Capturer::new().unwrap();
    let (mesh, atlas) = (skinned_square(), white());
    let mut list = rows(mesh, atlas, 20);
    let before = draw(&mut cap, &list);
    list.set_lighting(Lighting3d::LIGHTS_ONLY);
    let after = draw(&mut cap, &list);
    for row in 0..4 {
        let [was, is] = [&before, &after].map(|img| middle(img, 15, row));
        assert!(was < 40, "row {row} was lit before: {was}");
        assert!(is > 70, "row {row} is dark: {is}");
    }
}

#[test]
fn up_to_eight_lights_look_as_before_on_them() {
    let mut cap = Capturer::new().unwrap();
    let (mesh, atlas) = (skinned_square(), white());
    for lights in [0, 8] {
        let mut list = rows(mesh, atlas, lights);
        let before = draw(&mut cap, &list);
        list.set_lighting(Lighting3d::LIGHTS_ONLY);
        let after = draw(&mut cap, &list);
        let pairs = before.pixels.iter().zip(&after.pixels);
        let most = pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(most <= 1, "{lights} lights: {most}");
    }
}

#[test]
fn more_lights_than_fit_are_reported_once() {
    let gpu = &Gpu::new_headless().unwrap();
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut renderer = Renderer3d::new(gpu, format);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    let mut said = Vec::new();
    for lights in [128, 130, 131] {
        let mut list = DrawList3d::new();
        list.set_camera(Camera3d::look_at(
            at(0, 0, 250),
            WorldPos3::ORIGIN,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(50),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(100),
            },
        ));
        (0..lights).for_each(|k| list.push(1, light(k - 65)));
        list.set_lighting(Lighting3d::LIGHTS_ONLY);
        let (flat, plan) = (DrawList::default(), RenderPlan::default());
        let view = View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(5),
        };
        let mut frame = GameFrame::still(&flat, &plan, view, None, 255, 0, 60);
        (frame.prev_3d, frame.curr_3d) = (&list, &list);
        renderer.render_game_frame(gpu, &target, SIZE, &frame, false);
        said.push(renderer.take_lighting_messages());
    }
    assert!(said[0].is_empty() && said[2].is_empty(), "{said:?}");
    assert_eq!(
        said[1],
        [
            "render: 130 point and spot lights in one camera's view, and only the first 128 of them shine"
        ]
    );
}

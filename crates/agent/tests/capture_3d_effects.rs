use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Effects3d, Environment3d, Light3dKind, Material3d, Mesh3dId,
    ModelPack, Pose3d, Primitive3d, Projection3d, Shading3d, Sky3d, Tonemap3d,
};
use game::render::Viewport;
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;
use std::path::Path;

fn scene(environment: Environment3d) -> DrawList3d {
    let mut out = DrawList3d::new();
    let eye = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(6));
    out.set_camera(Camera3d::look_at(
        eye,
        WorldPos3::default(),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(45),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    out.set_environment(environment);
    out
}

fn emissive(strength: i32, turn: i32, tonemap: Tonemap3d) -> DrawList3d {
    let mut out = scene(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::rgb(0, 0, 0))),
        tonemap,
        ..Default::default()
    });
    let mut material = Material3d::pbr(Color::Rgba(Rgba::rgb(0, 0, 0)));
    material.shading = Shading3d::Unlit;
    material.emissive = Rgba::rgb(255, 255, 255);
    material.emissive_strength = Fx::from_int(strength);
    out.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                rot: QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(turn)),
                ..Default::default()
            },
            scale: Vec3Fx::splat(Fx::ratio(1, 2)),
            shape: Primitive3d::Box,
            material,
            cast_shadows: false,
        },
    );
    out
}

fn draw(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), [128, 128])
        .unwrap()
}

fn intermediate_pixels(image: &RgbaImage) -> usize {
    let center = image.pixel(64, 64)[1];
    (0..128)
        .flat_map(|y| (0..128).map(move |x| image.pixel(x, y)[1]))
        .filter(|&v| v > 8 && v.saturating_add(8) < center)
        .count()
}

#[test]
fn glow_and_smoothing_can_be_disabled_separately() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut bright = emissive(6, 0, Tonemap3d::Agx);
    let mut camera = bright.cameras()[0];
    camera.viewport = Viewport::LEFT_HALF;
    bright.set_camera(camera);
    camera.viewport = Viewport::RIGHT_HALF;
    bright.add_camera(camera);
    let glowing = draw(&mut cap, &bright);
    bright.set_effects(Effects3d {
        glow: false,
        ..Default::default()
    });
    let without_glow = draw(&mut cap, &bright);
    let outside = (32..64)
        .find(|&x| without_glow.pixel(x, 64)[1] < 5)
        .unwrap()
        + 2;
    bright.set_effects(Effects3d {
        smoothing: false,
        ..Default::default()
    });
    let without_smoothing = draw(&mut cap, &bright);
    for x in [outside, outside + 64] {
        assert!(glowing.pixel(x, 64)[1] > 20, "glow at x={x}");
        assert!(without_glow.pixel(x, 64)[1] < 5, "no glow at x={x}");
        assert!(
            without_smoothing.pixel(x, 64)[1] > 20,
            "glow without FXAA at x={x}"
        );
    }

    let mut dim = emissive(1, 23, Tonemap3d::Aces);
    dim.set_effects(Effects3d {
        glow: false,
        ..Default::default()
    });
    let smooth = draw(&mut cap, &dim);
    dim.set_effects(Effects3d {
        glow: false,
        smoothing: false,
        ..Default::default()
    });
    let unsmoothed = draw(&mut cap, &dim);
    assert!(intermediate_pixels(&smooth) > intermediate_pixels(&unsmoothed) + 10);
    assert_eq!(smooth.pixel(64, 64), unsmoothed.pixel(64, 64));
}

fn sky_lit() -> DrawList3d {
    let mut list = scene(Environment3d {
        sky: Sky3d::Solid(Color::White),
        tonemap: Tonemap3d::None,
        ..Default::default()
    });
    list.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::Z,
            },
            color: Color::White,
            intensity: Fx::ONE,
            shadows: false,
        },
    );
    list
}

fn polished_metal() -> Material3d {
    let mut metal = Material3d::pbr(Color::White);
    metal.metallic = 255;
    metal.roughness = 18;
    metal
}

fn captures_with_and_without_reflections(
    cap: &mut Capturer,
    list: &mut DrawList3d,
) -> [RgbaImage; 2] {
    let reflected = draw(cap, list);
    list.set_effects(Effects3d {
        sky_reflections: false,
        ..Default::default()
    });
    [reflected, draw(cap, list)]
}

#[test]
fn sky_reflections_can_be_disabled_without_dimming_the_sky() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut list = sky_lit();
    list.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d::default(),
            scale: Vec3Fx::splat(Fx::ONE),
            shape: Primitive3d::Sphere,
            material: polished_metal(),
            cast_shadows: false,
        },
    );
    let [reflected, diffuse] = captures_with_and_without_reflections(&mut cap, &mut list);
    let center = diffuse.pixel(64, 64)[1];
    assert!(reflected.pixel(64, 64)[1].saturating_sub(center) > 20);
    assert!(center > 20);
    assert_eq!(reflected.pixel(0, 0), diffuse.pixel(0, 0));
}

#[test]
fn sky_reflections_can_be_disabled_on_static_and_skinned_meshes() {
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../samples/packed/models");
    let blobs = ["beacon_prop.l3d", "hero_actor.l3d"].map(|name| {
        let path = models.join(name);
        let data = std::fs::read(&path)
            .unwrap_or_else(|err| panic!("could not read {}: {err}", path.display()));
        &*data.leak()
    });
    let pack = Box::leak(Box::new(ModelPack {
        blobs: Box::leak(Box::new(blobs)),
    }));

    let mut cap = Capturer::new().expect("headless gpu");
    let material_override = Some(polished_metal());
    for index in [0, 1] {
        let mut list = sky_lit();
        let mesh = Mesh3dId { pack, index };
        let pose = Pose3d::default();
        let scale = Vec3Fx::ONE;
        let item = if index == 0 {
            DrawItem3d::Mesh {
                pose,
                scale,
                mesh,
                submesh: None,
                material_override,
                cast_shadows: false,
            }
        } else {
            DrawItem3d::SkinnedMesh {
                pose,
                scale,
                mesh,
                group_mask: u64::MAX,
                skin_pose: list.alloc_skin_pose(&[Affine3::IDENTITY; 64]),
                morph_weights: list.push_morph_weights(&[]),
                material_override,
                cast_shadows: false,
            }
        };
        list.push(2, item);
        let [reflected, diffuse] = captures_with_and_without_reflections(&mut cap, &mut list);
        let changed = reflected
            .pixels
            .chunks_exact(4)
            .zip(diffuse.pixels.chunks_exact(4))
            .filter(|(with_sky, without_sky)| with_sky[1].saturating_sub(without_sky[1]) > 20)
            .count();
        assert!(
            changed > 30,
            "model {index} only reflected in {changed} pixels"
        );
        assert_eq!(reflected.pixel(0, 0), diffuse.pixel(0, 0));
    }
}

#[test]
fn clearing_a_draw_list_restores_its_default_effects() {
    let mut list = DrawList3d::new();
    assert_eq!(list.effects(), Effects3d::default());
    list.set_effects(Effects3d {
        glow: false,
        smoothing: false,
        sky_reflections: false,
    });
    assert!(list.is_empty(), "effects alone do not activate 3D");
    list.clear();
    assert!(list.is_empty());
    assert_eq!(list.effects(), Effects3d::default());
}

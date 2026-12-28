//! Scenes with more light use every point and spot light, and otherwise look as they did.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Environment3d, GeneratedMesh3d, Light3dKind,
    Lighting3d, Material3d, MeshData3d, Pose3d, Primitive3d, Projection3d, Sky3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::LightingStats3d;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [192, 108];

/// A place in tenths of a unit.
fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

fn quad() -> GeneratedMesh3d {
    let corner = |x, y| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::ZERO);
    GeneratedMesh3d::new(MeshData3d {
        positions: vec![corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1)],
        normals: vec![Vec3Fx::Z; 4],
        colors: vec![Rgba::new(255, 255, 255, 255); 4],
        uvs: Vec::new(),
        indices: vec![0, 1, 2, 0, 2, 3],
    })
    .unwrap()
}

/// A row of balls and one of generated plates in the dark, with a light in front of each of the first `lights` of 20
/// columns.
fn row(lights: i32, orthographic: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = match orthographic {
        true => Projection3d::Orthographic {
            half_height: Fx::from_int(12),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
        false => Projection3d::Perspective {
            fov_y: Angle::from_degrees(50),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    };
    list.set_camera(Camera3d::look_at(
        at(0, 0, 250),
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        projection,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ambient_intensity: Fx::ZERO,
        ..Environment3d::default()
    });
    let material = Material3d::pbr(Color::White);
    for column in 0..20 {
        let x = column * 20 - 190;
        let glass = Material3d {
            alpha_mode: AlphaMode3d::Blend,
            base_color: Color::Rgba(Rgba::new(255, 255, 255, 200)),
            ..material
        };
        let pose = |y| Pose3d {
            pos: at(x, y, 0),
            rot: QuatFx::IDENTITY,
        };
        let ball = |y, material| DrawItem3d::Primitive {
            pose: pose(y),
            scale: Vec3Fx::ONE,
            shape: Primitive3d::Sphere,
            material,
            cast_shadows: false,
        };
        list.push(1, ball(30, material));
        list.push(1, ball(0, glass));
        list.push(
            1,
            DrawItem3d::GeneratedMesh {
                pose: pose(-30),
                scale: Vec3Fx::ONE,
                mesh: quad(),
                material,
                textures: None,
                cast_shadows: false,
            },
        );
    }
    for column in 0..lights {
        let range = Fx::from_int(6);
        let pos = at(column * 20 - 190, 0, 25);
        let kind = match column % 2 {
            0 => Light3dKind::Point { pos, range },
            _ => Light3dKind::Spot {
                pos,
                direction: -Vec3Fx::Z,
                range,
                inner_cone: Angle::from_degrees(50),
                outer_cone: Angle::from_degrees(70),
            },
        };
        list.push(
            2,
            DrawItem3d::Light {
                kind,
                color: Color::White,
                intensity: Fx::from_int(30),
                shadows: false,
            },
        );
    }
    list
}

fn draw(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// The brightest value in a column of the picture, for each of the 20 of the scene, in one of its three rows.
///
/// A row is 14 pixels high.
fn columns(img: &RgbaImage, row: u32) -> Vec<u8> {
    let part = |c: u32, y: u32| {
        let xs = c * SIZE[0] / 20..(c + 1) * SIZE[0] / 20;
        xs.map(|x| img.pixel(x, y)[1]).max().unwrap()
    };
    let rows = 33 + row * 14..47 + row * 14;
    (0..20)
        .map(|c| rows.clone().map(|y| part(c, y)).max().unwrap())
        .collect()
}

#[test]
fn lights_after_the_eighth_shine() {
    let mut cap = Capturer::new().unwrap();
    for orthographic in [false, true] {
        let mut list = row(20, orthographic);
        let before = draw(&mut cap, &list);
        list.set_lighting(Lighting3d::LIGHTS_ONLY);
        let after = draw(&mut cap, &list);
        for row in 0..3 {
            let [before, after] = [&before, &after].map(|img| columns(img, row));
            assert!(before[13] < 60, "row {row} was lit before: {before:?}");
            assert!(after.iter().all(|&v| v > 75), "row {row}: {after:?}");
        }
    }
}

#[test]
fn up_to_eight_lights_look_as_before() {
    let mut cap = Capturer::new().unwrap();
    for lights in [0, 3, 8] {
        let mut list = row(lights, false);
        let before = draw(&mut cap, &list);
        list.set_lighting(Lighting3d::LIGHTS_ONLY);
        let after = draw(&mut cap, &list);
        let pairs = before.pixels.iter().zip(&after.pixels);
        let most = pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(most <= 1, "{lights} lights: {most}");
    }
}

#[test]
fn a_scene_without_the_setting_makes_nothing_for_it() {
    let mut cap = Capturer::new().unwrap();
    let mut list = row(20, false);
    let before = draw(&mut cap, &list);
    assert_eq!(
        cap.composer().d3().lighting_stats(),
        LightingStats3d::default()
    );
    list.set_lighting(Lighting3d::LIGHTS_ONLY);
    draw(&mut cap, &list);
    let stats = cap.composer().d3().lighting_stats();
    assert!(stats.pipelines > 0 && stats.texture_bytes > 0, "{stats:?}");
    let off = draw(&mut cap, &row(20, false));
    assert_eq!(off.pixels, before.pixels);
    assert_eq!(cap.composer().d3().lighting_stats().texture_bytes, 0);
}

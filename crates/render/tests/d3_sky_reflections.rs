#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;

fn luma(px: [u8; 4]) -> u32 {
    (2126 * u32::from(px[0]) + 7152 * u32::from(px[1]) + 722 * u32::from(px[2])) / 10_000
}

fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn list(eye: WorldPos3, sky: Sky3d, ambient: Fx, sun: Vec3Fx, sun_strength: Fx) -> DrawList3d {
    let mut list = DrawList3d::new();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(45),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(50),
    };
    list.set_camera(Camera3d::look_at(
        eye,
        WorldPos3::default(),
        Vec3Fx::Y,
        proj,
    ));
    list.set_environment(Environment3d {
        sky,
        ambient_intensity: ambient,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional { direction: sun },
            color: Color::White,
            intensity: sun_strength,
            shadows: true,
        },
    );
    list
}

fn shape(shape: Primitive3d, pos: WorldPos3, scale: Vec3Fx, material: Material3d) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale,
        shape,
        material,
        cast_shadows: true,
    }
}

fn metal(roughness: u8) -> Material3d {
    let mut m = Material3d::pbr(Color::Rgba(Rgba::rgb(205, 210, 220)));
    (m.roughness, m.metallic) = (roughness, 255);
    m
}

/// A ball lit from behind, so the side the camera sees has only the sky's light.
fn ball(cap: &mut Capturer, material: Material3d, ambient: Fx) -> [u32; 2] {
    let sky = Sky3d::Gradient {
        zenith: Color::Rgba(Rgba::rgb(230, 240, 255)),
        horizon: Color::Rgba(Rgba::rgb(90, 120, 160)),
        nadir: Color::Rgba(Rgba::rgb(10, 10, 10)),
    };
    let mut l = list(at(0, 0, 3), sky, ambient, Vec3Fx::Z, Fx::ONE);
    let size = Vec3Fx::splat(Fx::from_int(2));
    l.push(2, shape(Primitive3d::Sphere, at(0, 0, 0), size, material));
    let img = cap
        .capture_3d(&l, &DrawList::default(), [128, 128])
        .unwrap();
    [luma(img.pixel(64, 38)), luma(img.pixel(64, 90))]
}

#[test]
fn shiny_things_show_the_sky_and_no_ambient_light_means_no_reflection() {
    let mut cap = Capturer::new().expect("headless gpu");
    let half = Fx::ratio(1, 2);
    let [top, bottom] = ball(&mut cap, metal(18), half);
    let [dull_top, dull_bottom] = ball(&mut cap, metal(245), half);
    assert!(top > dull_top + 15, "polished {top}, dull {dull_top}");
    assert!(
        top - bottom > dull_top.abs_diff(dull_bottom) + 15,
        "a mirror shows sky above ({top}) and ground below ({bottom})"
    );
    let dark = ball(&mut cap, metal(18), Fx::ZERO);
    assert!(dark[0] < 4, "ambient 0 still reflects: {dark:?}");
}

#[test]
fn a_shiny_floor_in_shadow_shows_no_sun() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut shot = |sun: Fx| {
        let down = Vec3Fx::new(Fx::ZERO, -Fx::ONE, Fx::ONE);
        let sky = Sky3d::Solid(Color::Rgba(Rgba::rgb(60, 60, 60)));
        let mut l = list(at(0, 5, 5), sky, Fx::ratio(1, 2), down, sun);
        let flat = Vec3Fx::new(Fx::from_int(12), Fx::ratio(1, 5), Fx::from_int(12));
        l.push(2, shape(Primitive3d::Box, at(0, 0, 0), flat, metal(120)));
        let roof = Vec3Fx::new(Fx::from_int(4), Fx::ratio(1, 5), Fx::from_int(4));
        // In front of the sun's mirror image in the middle of the floor, and above what the camera sees.
        l.push(3, shape(Primitive3d::Box, at(0, 8, -8), roof, metal(120)));
        cap.capture_3d(&l, &DrawList::default(), [128, 128])
            .unwrap()
            .pixel(64, 64)
    };
    let (night, shaded) = (luma(shot(Fx::ZERO)), luma(shot(Fx::from_int(4))));
    assert!(night > 20, "the floor shows the sky: {night}");
    assert!(
        shaded.abs_diff(night) <= 2,
        "the sun shines through the roof: {shaded} against {night}"
    );
}

#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Material3d, Pose3d, Primitive3d, Projection3d,
    Shading3d, Sky3d, Tonemap3d,
};
use game::render::Viewport;
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [128, 128];

fn camera(viewport: Viewport) -> Camera3d {
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(45),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(50),
    };
    let eye = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(6));
    let mut cam = Camera3d::look_at(eye, WorldPos3::default(), Vec3Fx::Y, proj);
    cam.viewport = viewport;
    cam
}

/// A black scene with one box that needs no light, `strength` times as bright as its colour.
fn scene(tonemap: Tonemap3d, strength: i32, size: Fx, turn: i32) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(camera(Viewport::FULL));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::rgb(0, 0, 0))),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap,
    });
    let mut material = Material3d::pbr(Color::Rgba(Rgba::rgb(0, 0, 0)));
    material.shading = Shading3d::Unlit;
    material.emissive = Rgba::rgb(255, 255, 255);
    material.emissive_strength = Fx::from_int(strength);
    list.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(turn)),
            },
            scale: Vec3Fx::splat(size),
            shape: Primitive3d::Box,
            material,
            cast_shadows: false,
        },
    );
    list
}

fn draw(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// How many pixels are neither the black sky nor the box's own brightness.
fn in_between(img: &RgbaImage) -> usize {
    let full = u32::from(img.pixel(64, 64)[1]);
    let mut n = 0;
    for y in 0..SIZE[1] {
        for x in 0..SIZE[0] {
            let v = u32::from(img.pixel(x, y)[1]);
            n += usize::from(v > 8 && v + 8 < full);
        }
    }
    n
}

/// The first black pixel right of the box, on the middle row of a picture without glow.
fn first_outside(img: &RgbaImage) -> u32 {
    (64..SIZE[0]).find(|&x| img.pixel(x, 64)[1] < 5).unwrap()
}

#[test]
fn only_colours_brighter_than_the_screen_glow_and_none_leaves_them_alone() {
    let mut cap = Capturer::new().expect("headless gpu");
    let half = Fx::ratio(1, 2);
    let plain = draw(&mut cap, &scene(Tonemap3d::None, 6, half, 0));
    let x = first_outside(&plain) + 2;
    assert_eq!(plain.pixel(x, 64)[1], 0, "None draws colours as written");
    let bright = draw(&mut cap, &scene(Tonemap3d::Agx, 6, half, 0));
    assert!(bright.pixel(x, 64)[1] > 20, "a strong emissive glows");
    let dim = draw(&mut cap, &scene(Tonemap3d::Agx, 0, half, 0));
    assert!(dim.pixel(x, 64)[1] < 5, "nothing glows without strength");
}

#[test]
fn slanted_edges_are_smooth_unless_the_tone_map_is_none() {
    let mut cap = Capturer::new().expect("headless gpu");
    let smooth = draw(&mut cap, &scene(Tonemap3d::Aces, 1, Fx::from_int(2), 20));
    let hard = draw(&mut cap, &scene(Tonemap3d::None, 1, Fx::from_int(2), 20));
    assert_eq!(in_between(&hard), 0, "None keeps every edge hard");
    let soft = in_between(&smooth);
    assert!(soft > 40, "only {soft} pixels were smoothed");
}

#[test]
fn a_very_bright_spot_does_not_leave_dots_around_itself() {
    let mut cap = Capturer::new().expect("headless gpu");
    let small = Fx::ratio(1, 20);
    let strong = draw(&mut cap, &scene(Tonemap3d::Aces, 10, small, 0));
    let huge = draw(&mut cap, &scene(Tonemap3d::Aces, 2000, small, 0));
    let around = |img: &RgbaImage| (66..74).map(|x| img.pixel(x, 64)[1]).collect::<Vec<_>>();
    let far = first_outside(&draw(&mut cap, &scene(Tonemap3d::None, 1, small, 0))) + 3;
    let (a, b) = (strong.pixel(far, 64)[1], huge.pixel(far, 64)[1]);
    assert!(a > 0, "the spot glows: {:?}", around(&strong));
    assert!(
        b <= a.saturating_add(12),
        "{:?} against {:?}",
        around(&huge),
        around(&strong)
    );
}

#[test]
fn one_players_glow_stays_out_of_the_other_players_view() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut list = scene(Tonemap3d::Aces, 6, Fx::from_int(20), 0);
    let view = |look_z: i32, viewport| {
        let at = |z| WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(z));
        let proj = camera(viewport).projection;
        let mut cam = Camera3d::look_at(at(20), at(look_z), Vec3Fx::Y, proj);
        cam.viewport = viewport;
        cam
    };
    list.set_camera(view(0, Viewport::LEFT_HALF));
    list.add_camera(view(40, Viewport::RIGHT_HALF));
    let img = draw(&mut cap, &list);
    assert!(img.pixel(63, 64)[1] > 200, "the box fills the left view");
    assert!(img.pixel(58, 64)[1] > 200);
    for x in 64..72 {
        let p = img.pixel(x, 64);
        assert!(p[1] < 5, "the left view shows at {x}: {p:?}");
    }
}

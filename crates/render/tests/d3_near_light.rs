//! Near surfaces shade each other and pass light on, in their own colour, and flat or far ones are left alone.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Lighting3d, Material3d, Pose3d,
    Primitive3d, Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 120];
const WHITE: Rgba = Rgba::new(255, 255, 255, 255);

fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

/// A box with its middle and sides in tenths of a unit.
fn block(list: &mut DrawList3d, middle: [i32; 3], sides: [i32; 3], color: Rgba) {
    let [x, y, z] = middle;
    let [w, h, d] = sides.map(|s| Fx::ratio(s, 10));
    let mut material = Material3d::pbr(Color::Rgba(color));
    material.roughness = 255;
    list.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: at(x, y, z),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(w, h, d),
            shape: Primitive3d::Box,
            material,
            cast_shadows: false,
        },
    );
}

/// A white floor in the light of the sky, seen from the front and above.
fn floor(ambient: Fx, orthographic: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = match orthographic {
        true => Projection3d::Orthographic {
            half_height: Fx::from_int(3),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
        false => Projection3d::Perspective {
            fov_y: Angle::from_degrees(50),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    };
    list.set_camera(Camera3d::look_at(
        at(0, 40, 60),
        at(0, 0, 0),
        Vec3Fx::Y,
        projection,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::White),
        ambient_intensity: ambient,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    block(&mut list, [0, -5, 0], [200, 10, 200], WHITE);
    list
}

fn sun(list: &mut DrawList3d, [x, y, z]: [i32; 3]) {
    list.push(
        2,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10)),
            },
            color: Color::White,
            intensity: Fx::ratio(12, 10),
            shadows: false,
        },
    );
}

fn draw(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// The pictures without the setting and with it.
fn both(list: &mut DrawList3d, lighting: Lighting3d) -> [RgbaImage; 2] {
    let mut cap = Capturer::new().unwrap();
    let before = draw(&mut cap, list);
    list.set_lighting(lighting);
    [before, draw(&mut cap, list)]
}

/// The mean of the 5 by 5 pixels around a place.
fn mean(img: &RgbaImage, x: u32, y: u32) -> [i32; 3] {
    [0, 1, 2].map(|c| {
        let around = (0..25).map(|i| i32::from(img.pixel(x + i % 5 - 2, y + i / 5 - 2)[c]));
        around.sum::<i32>() / 25
    })
}

const CONTACT: Lighting3d = Lighting3d {
    contact: Fx::ONE,
    bounce: Fx::ZERO,
    reach: Fx::ONE,
};

#[test]
fn a_flat_floor_stays_as_it_is() {
    for orthographic in [false, true] {
        let mut list = floor(Fx::ratio(1, 2), orthographic);
        sun(&mut list, [2, -10, -3]);
        let [before, after] = both(&mut list, Lighting3d::default());
        for (x, y) in [(20, 30), (80, 60), (140, 110), (80, 110), (40, 90)] {
            let [a, b] = [&before, &after].map(|img| mean(img, x, y)[1]);
            assert!(
                a.abs_diff(b) <= 3,
                "{orthographic} at {x}, {y}: {a} and {b}"
            );
        }
    }
}

#[test]
fn the_foot_of_a_wall_is_darker_and_places_far_from_it_are_not() {
    for orthographic in [false, true] {
        let mut list = floor(Fx::ratio(1, 2), orthographic);
        block(&mut list, [0, 10, -10], [200, 20, 10], WHITE);
        let [before, after] = both(&mut list, CONTACT);
        // The wall meets the floor half a unit behind the middle of the picture, which is 6 to 11 pixels above it.
        let dark = |y: u32| mean(&before, 80, y)[1] - mean(&after, 80, y)[1];
        assert!(dark(56) > 6, "{orthographic}: {} at the foot", dark(56));
        assert!(dark(56) > dark(68) + 4, "{orthographic}: {}", dark(68));
        assert!(dark(110).abs() <= 3, "{orthographic}: {}", dark(110));
    }
}

#[test]
fn a_red_wall_makes_the_floor_beside_it_red_and_a_white_one_does_not() {
    let bounce = Lighting3d {
        contact: Fx::ZERO,
        reach: Fx::from_int(2),
        ..Lighting3d::default()
    };
    let gain = |wall: Rgba| {
        let mut list = floor(Fx::ratio(1, 10), false);
        block(&mut list, [0, 10, -10], [200, 20, 10], wall);
        sun(&mut list, [0, -3, -10]);
        let [before, after] = both(&mut list, bounce);
        let [a, b] = [&before, &after].map(|img| mean(img, 80, 62));
        [0, 1, 2].map(|c| b[c] - a[c])
    };
    let [r, g, b] = gain(Rgba::new(255, 0, 0, 255));
    assert!(r > 6 && g.abs() <= 1 && b.abs() <= 1, "{r} {g} {b}");
    let [r, g, b] = gain(WHITE);
    assert!(r > 6, "{r}");
    assert!((r - g).abs() <= 1 && (r - b).abs() <= 1, "{r} {g} {b}");
}

#[test]
fn a_white_room_has_no_tint_whatever_the_strengths() {
    for (contact, bounce) in [(1, 1), (0, 1), (1, 3)] {
        let mut list = floor(Fx::ratio(3, 10), false);
        block(&mut list, [0, 10, -10], [200, 20, 10], WHITE);
        block(&mut list, [-25, 10, 0], [10, 20, 200], WHITE);
        sun(&mut list, [-4, -6, -5]);
        let lighting = Lighting3d {
            contact: Fx::from_int(contact),
            bounce: Fx::ratio(bounce, 3),
            reach: Fx::from_int(2),
        };
        let [_, after] = both(&mut list, lighting);
        for px in after.pixels.chunks_exact(4) {
            let spread = px[..3].iter().max().unwrap() - px[..3].iter().min().unwrap();
            assert!(spread <= 1, "{contact} {bounce}: {px:?}");
        }
    }
}

#[test]
fn the_picture_does_not_depend_on_the_one_before() {
    let mut cap = Capturer::new().unwrap();
    let mut first = floor(Fx::ratio(1, 2), false);
    block(&mut first, [0, 10, -10], [200, 20, 10], WHITE);
    first.set_lighting(Lighting3d::default());
    let mut second = floor(Fx::ratio(1, 2), false);
    block(
        &mut second,
        [10, 5, 10],
        [10, 10, 10],
        Rgba::new(0, 0, 255, 255),
    );
    second.set_lighting(Lighting3d::default());
    let a = draw(&mut cap, &first);
    draw(&mut cap, &second);
    cap.capture_3d(&second, &DrawList::default(), [77, 41])
        .unwrap();
    assert_eq!(draw(&mut cap, &first).pixels, a.pixels);
}

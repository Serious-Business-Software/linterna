//! Light between surfaces keeps to its own surface on small steps, also with a long reach, and is found at every depth.

use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Lighting3d, Material3d, Pose3d, Primitive3d,
    Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::readback::RgbaImage;

/// A place in hundredths of a unit.
fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

/// Looks straight down from `eye`, with 60 pixels to a unit.
fn from_above(eye: WorldPos3) -> DrawList3d {
    let mut list = DrawList3d::new();
    let below = eye - Vec3Fx::Y;
    list.set_camera(Camera3d::look_at(
        eye,
        below,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-1)),
        Projection3d::Orthographic {
            half_height: Fx::ONE,
            near: Fx::from_int(-20),
            far: Fx::from_int(20),
        },
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::White),
        ambient_intensity: Fx::ratio(1, 2),
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list
}

fn block(list: &mut DrawList3d, [x, y, z]: [i32; 3], [w, h, d]: [i32; 3]) {
    list.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: at(x, y, z),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::ratio(w, 100), Fx::ratio(h, 100), Fx::ratio(d, 100)),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::White),
            cast_shadows: false,
        },
    );
}

/// How much darker the middle row gets with contact shading.
fn darker(list: &DrawList3d, reach: i32) -> Vec<i32> {
    let mut cap = Capturer::new().unwrap();
    let mut draw = |lighting| -> RgbaImage {
        let mut list = list.clone();
        list.set_lighting(lighting);
        cap.capture_3d(&list, &DrawList::default(), [160, 120])
            .unwrap()
    };
    let contact = Lighting3d {
        bounce: Fx::ZERO,
        reach: Fx::from_int(reach),
        ..Lighting3d::default()
    };
    let [before, after] = [Lighting3d::LIGHTS_ONLY, contact].map(&mut draw);
    let green = |img: &RgbaImage, x| i32::from(img.pixel(x, 60)[1]);
    (0..160)
        .map(|x| green(&before, x) - green(&after, x))
        .collect()
}

#[test]
fn a_trench_does_not_darken_the_ground_beside_it() {
    // Ground on both sides of a trench that is 0.2 wide and 0.2 deep.
    let mut list = from_above(at(0, 500, 0));
    block(&mut list, [0, -70, 0], [2000, 100, 2000]);
    block(&mut list, [-510, -10, 0], [1000, 20, 2000]);
    block(&mut list, [510, -10, 0], [1000, 20, 2000]);
    for reach in [1, 10] {
        let row = darker(&list, reach);
        assert!(row[80] > 20, "reach {reach}, in the trench: {}", row[80]);
        for x in (60..73).chain(87..100) {
            assert!(row[x] <= 1, "reach {reach} at {x}: {}", row[x]);
        }
    }
}

#[test]
fn a_floor_at_the_height_of_an_orthographic_eye_is_shaded_too() {
    let foot = |eye: i32| {
        let mut list = from_above(at(0, eye, 0));
        block(&mut list, [0, -50, 0], [2000, 100, 2000]);
        block(&mut list, [530, 15, 0], [1000, 30, 2000]);
        darker(&list, 1)[92]
    };
    let [above, level] = [foot(300), foot(0)];
    assert!(above > 8, "{above}");
    assert_eq!(level, above);
}

//! Shapes that are drawn after one another look as each of them does when it is drawn alone.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Light3dKind, Lighting3d, Material3d, Pose3d, Primitive3d,
    Projection3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::{CapturePass3d, Capturer};

const CELL: u32 = 40;
const ACROSS: usize = 4;
const SIZE: [u32; 2] = [CELL * ACROSS as u32; 2];

/// What stands in each cell, and whether both of its sides are drawn. Some repeat the one before, and in some only the
/// shape or only the sides change.
fn shapes() -> Vec<(Primitive3d, bool)> {
    use Primitive3d::{Box, Capsule, Cone, Cylinder, Plane, Ramp, Sphere};
    let capsule = |halves: i32| Capsule {
        half_height: Fx::ratio(halves, 2),
        radius: Fx::ratio(1, 2),
    };
    vec![
        (Box, false),
        (Box, false),
        (Box, true),
        (Sphere, true),
        (Sphere, false),
        (capsule(1), false),
        (capsule(2), false),
        (capsule(2), true),
        (Plane, false),
        (Plane, true),
        (Cone, true),
        (Ramp, false),
        (Box, false),
        (Plane, true),
        (Cylinder, true),
        (Cylinder, false),
    ]
}

/// The cells from above, with only one of the shapes or with all. Some planes are seen from behind.
fn scene(only: Option<usize>, lamps: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    let side = Fx::from_int(ACROSS as i32 * 4);
    let eye = WorldPos3::from_units(Fx::ZERO, Fx::from_int(20), Fx::ZERO);
    let projection = Projection3d::Orthographic {
        half_height: side / Fx::from_int(2),
        near: Fx::ONE,
        far: Fx::from_int(40),
    };
    list.set_camera(Camera3d::look_at(
        eye,
        WorldPos3::default(),
        -Vec3Fx::Z,
        projection,
    ));
    if lamps {
        list.set_lighting(Lighting3d::LIGHTS_ONLY);
    }
    let sun = DrawItem3d::Light {
        kind: Light3dKind::Directional {
            direction: Vec3Fx::new(Fx::ratio(1, 4), -Fx::ONE, Fx::ratio(1, 8)),
        },
        color: Color::White,
        intensity: Fx::from_int(3),
        shadows: true,
    };
    list.push(1000, sun);
    let mut add = |id: u32, pos, rot, size: Vec3Fx, shape, double_sided| {
        let item = DrawItem3d::Primitive {
            pose: Pose3d { pos, rot },
            scale: size,
            shape,
            material: Material3d {
                double_sided,
                ..Material3d::pbr(Color::Rgba(Rgba::rgb(200, 40 + id as u8 * 9, 90)))
            },
            cast_shadows: true,
        };
        list.push(id, item);
    };
    for (i, (shape, both)) in shapes().into_iter().enumerate() {
        if only.is_some_and(|only| only != i) {
            continue;
        }
        let place = |cell: usize| Fx::from_int(cell as i32 * 4 - 6);
        let pos = WorldPos3::from_units(place(i % ACROSS), Fx::ZERO, place(i / ACROSS));
        let degrees = if i == 13 { 160 } else { 20 };
        let rot = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(degrees));
        add(i as u32 + 1, pos, rot, Vec3Fx::ONE, shape, both);
    }
    // Last, so that what is drawn alone finds nothing set.
    let floor = WorldPos3::from_units(Fx::ZERO, Fx::from_int(-2), Fx::ZERO);
    let whole = Vec3Fx::new(side, Fx::ONE, side);
    add(0, floor, QuatFx::IDENTITY, whole, Primitive3d::Box, false);
    list
}

#[test]
fn each_shape_looks_as_it_does_alone() {
    use CapturePass3d::{Color as Picture, Depth, ObjectId, Wireframe, WorldNormal};
    let mut cap = Capturer::new().unwrap();
    let none = DrawList::default();
    for (pass, lamps) in [
        (Picture, false),
        (Picture, true),
        (Depth, false),
        (WorldNormal, false),
        (ObjectId, false),
        (Wireframe, false),
    ] {
        let mut draw = |only| {
            let image = cap.capture_pass_3d(&scene(only, lamps), &none, SIZE, pass);
            image.unwrap()
        };
        let together = draw(None);
        for i in 0..shapes().len() {
            let alone = draw(Some(i));
            let (left, top) = (i % ACROSS, i / ACROSS);
            let mut seen = 0;
            for y in 0..CELL {
                for x in 0..CELL {
                    let at = [left as u32 * CELL + x, top as u32 * CELL + y];
                    let (a, b) = (together.pixel(at[0], at[1]), alone.pixel(at[0], at[1]));
                    assert!(a == b, "{pass:?} {lamps} {i} at {at:?}: {a:?} {b:?}");
                    seen += u32::from(a != together.pixel(0, 0));
                }
            }
            assert!(seen > 20, "{pass:?} {i}");
        }
    }
}

//! The scene with which the render check looks at shadows of lamps: a wall between a point lamp and a floor, and a post
//! in the cone of a spot light. Both sides draw it.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, LampShadows3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d,
};
use game::{Color, Rgba};

/// Places here are in tenths of a unit.
type Place = [i32; 3];

fn at([x, y, z]: Place) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

fn way([x, y, z]: Place) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

/// The frames that are drawn in turn: no shadows, shadows, the same again, and the post somewhere else.
pub const FRAMES: [(bool, i32); 4] = [(false, 20), (true, 20), (true, 20), (true, 26)];

/// The scene from above, with its post this far to the right.
pub fn lamp_scene((shadows, post): (bool, i32)) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let north = Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-1));
    list.set_camera(Camera3d::look_at(
        at([0, 80, 0]),
        at([0; 3]),
        north,
        projection,
    ));
    if shadows {
        list.set_lamp_shadows(LampShadows3d::default());
    }
    let block = |place, size| DrawItem3d::Primitive {
        pose: Pose3d {
            pos: at(place),
            rot: QuatFx::IDENTITY,
        },
        scale: way(size),
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::Rgba(Rgba::rgb(200, 200, 200))),
        cast_shadows: true,
    };
    let light = |kind| DrawItem3d::Light {
        kind,
        color: Color::White,
        intensity: Fx::from_int(8),
        shadows: true,
    };
    let items = [
        block([0, -1, 0], [200, 2, 120]),
        block([-30, 10, 0], [2, 20, 60]),
        block([post, 5, 0], [4, 10, 4]),
        light(Light3dKind::Point {
            pos: at([-50, 15, 0]),
            range: Fx::from_int(6),
        }),
        light(Light3dKind::Spot {
            pos: at([post, 40, 20]),
            direction: way([0, -40, -20]),
            range: Fx::from_int(8),
            inner_cone: Angle::from_degrees(30),
            outer_cone: Angle::from_degrees(35),
        }),
    ];
    for (id, item) in (1..).zip(items) {
        list.push(id, item);
    }
    list
}

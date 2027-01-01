//! Scenes with lamps and things that stand in their light. Places are in tenths of a unit.
#![allow(dead_code)]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, LampShadows3d, Light3dKind, Lighting3d,
    Material3d, Pose3d, Primitive3d, Projection3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::{LampShadowStats3d, ViewStats3d};

pub const SIZE: [u32; 2] = [160, 120];

pub fn at([x, y, z]: [i32; 3]) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

pub fn way([x, y, z]: [i32; 3]) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

pub fn pose(place: [i32; 3]) -> Pose3d {
    Pose3d {
        pos: at(place),
        rot: QuatFx::IDENTITY,
    }
}

/// A camera 60 degrees high.
pub fn camera(eye: [i32; 3], to: [i32; 3]) -> Camera3d {
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let up = match eye[0] == to[0] && eye[2] == to[2] {
        true => Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-1)),
        false => Vec3Fx::Y,
    };
    Camera3d::look_at(at(eye), at(to), up, projection)
}

pub fn grey() -> Material3d {
    Material3d::pbr(Color::Rgba(Rgba::new(200, 200, 200, 255)))
}

/// A box with its middle at a place.
pub fn block(place: [i32; 3], size: [i32; 3]) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: pose(place),
        scale: way(size),
        shape: Primitive3d::Box,
        material: grey(),
        cast_shadows: true,
    }
}

pub fn light(kind: Light3dKind, shadows: bool) -> DrawItem3d {
    DrawItem3d::Light {
        kind,
        color: Color::White,
        intensity: Fx::from_int(8),
        shadows,
    }
}

pub fn point(place: [i32; 3], range: i32) -> DrawItem3d {
    let (pos, range) = (at(place), Fx::ratio(range, 10));
    light(Light3dKind::Point { pos, range }, true)
}

/// A spot light whose cone is `outer` degrees wide from its middle to its edge.
pub fn spot(place: [i32; 3], to: [i32; 3], range: i32, outer: i32) -> DrawItem3d {
    let kind = Light3dKind::Spot {
        pos: at(place),
        direction: way([0, 1, 2].map(|k| to[k] - place[k])),
        range: Fx::ratio(range, 10),
        inner_cone: Angle::from_degrees(outer - 1),
        outer_cone: Angle::from_degrees(outer),
    };
    light(kind, true)
}

pub fn sun(to: [i32; 3], shadows: bool) -> DrawItem3d {
    light(Light3dKind::Directional { direction: way(to) }, shadows)
}

/// A dim scene with these things in it, and all of its lamps.
pub fn scene(camera: Camera3d, items: &[DrawItem3d]) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(camera);
    list.set_environment(Environment3d {
        ambient_intensity: Fx::ratio(1, 10),
        ..Environment3d::default()
    });
    list.set_lighting(Lighting3d::LIGHTS_ONLY);
    for (id, item) in (1..).zip(items) {
        list.push(id, item.clone());
    }
    list
}

/// The same with shadows from up to `most` lamps.
pub fn shadowed(list: &DrawList3d, most: u8) -> DrawList3d {
    let mut list = list.clone();
    list.set_lamp_shadows(LampShadows3d::new(most));
    list
}

pub struct Drawn {
    pub pixels: Vec<u8>,
    pub view: ViewStats3d,
    pub lamps: LampShadowStats3d,
}

pub fn draw(cap: &mut Capturer, list: &DrawList3d) -> Drawn {
    let picture = cap.capture_3d(list, &DrawList::default(), SIZE).unwrap();
    let d3 = cap.composer().d3();
    Drawn {
        pixels: picture.pixels,
        view: d3.view_stats(),
        lamps: d3.lamp_shadow_stats(),
    }
}

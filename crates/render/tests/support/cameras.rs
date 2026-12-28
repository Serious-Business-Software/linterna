//! Cameras around the things of `every_kind.rs`, and pictures with and without what they do not see.
#![allow(dead_code)]

use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::DrawList;
use game::d3::{Camera3d, DrawList3d, Projection3d};
use render::capture::Capturer;
use render::d3::ViewStats3d;

pub const SIZE: [u32; 2] = [160, 120];

pub fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

pub fn narrow(degrees: i32) -> Projection3d {
    Projection3d::Perspective {
        fov_y: Angle::from_degrees(degrees),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(60),
    }
}

pub fn flat(tenths: i32) -> Projection3d {
    Projection3d::Orthographic {
        half_height: Fx::ratio(tenths, 10),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(60),
    }
}

pub fn camera(eye: [i32; 3], to: [i32; 3], projection: Projection3d) -> Camera3d {
    let [eye, to] = [eye, to].map(|[x, y, z]| at(x, y, z));
    Camera3d::look_at(eye, to, Vec3Fx::Y, projection)
}

/// Cameras close to the things, so that some are in view, some are cut by its sides, and some are out of it.
pub fn cameras() -> Vec<Camera3d> {
    let mut all = Vec::new();
    for (i, x) in (-60..=60).step_by(24).enumerate() {
        let y = [30, -20, 5][i % 3];
        all.push(camera([x, y, 45], [x / 2, -y, 0], narrow(50)));
        all.push(camera([x, y, 60], [x, y, 0], flat(13)));
    }
    // From among them, from the side, and facing away.
    all.push(camera([0, 8, 6], [60, 0, 0], narrow(80)));
    all.push(camera([-70, 0, 20], [0, 0, 0], narrow(20)));
    all.push(camera([0, 0, 60], [0, 0, 120], narrow(60)));
    all
}

/// The picture with and without what is out of view, and what each took.
pub fn both(cap: &mut Capturer, list: &DrawList3d) -> [(Vec<u8>, ViewStats3d); 2] {
    [false, true].map(|unseen| {
        cap.composer().d3_mut().draw_unseen(unseen);
        let picture = cap.capture_3d(list, &DrawList::default(), SIZE).unwrap();
        (picture.pixels, cap.composer().d3().view_stats())
    })
}

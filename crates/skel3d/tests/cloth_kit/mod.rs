//! Skeletons and settings that the tests of the cloth share.
#![allow(dead_code)]

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{Bone3dId, BoneData3d, ClothFeel3d, ClothRow3d, ClothSheet3d, SkeletonData3d};

pub const ROOT: Bone3dId = Bone3dId(0);
/// How long a bone of the cloth is, in hundredths.
pub const LINK: i32 = 30;

/// Hundredths of a unit.
pub fn vec(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

pub fn bone(parent: Option<Bone3dId>, at: Vec3Fx) -> BoneData3d {
    BoneData3d {
        name: String::new(),
        parent,
        rest_pos: at,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    }
}

/// The root and one more bone on it that nothing hangs on, and then rows of `links` bones that hang down from `tops`.
/// Bone `k` of row `r` is number `2 + r * links + k`.
pub fn rows_from(tops: &[Vec3Fx], links: u16) -> SkeletonData3d {
    let mut bones = vec![bone(None, Vec3Fx::ZERO), bone(Some(ROOT), Vec3Fx::ZERO)];
    for &top in tops {
        bones.push(bone(Some(ROOT), top));
        for _ in 1..links {
            let over = Bone3dId(bones.len() as u16 - 1);
            bones.push(bone(Some(over), vec(0, -LINK, 0)));
        }
    }
    SkeletonData3d::new(bones).unwrap()
}

pub fn id(row: u16, link: u16, links: u16) -> Bone3dId {
    Bone3dId(2 + row * links + link)
}

pub fn row(row: u16, links: u16, out: Vec3Fx) -> ClothRow3d {
    ClothRow3d {
        bones: (0..links).map(|k| id(row, k, links)).collect(),
        tail: vec(0, -LINK, 0),
        out,
    }
}

/// `rows` rows side by side along X, a fifth of a unit apart, with their pins at a height of 1. Z is out.
pub fn curtain(rows: u16, links: u16, feel: ClothFeel3d) -> (SkeletonData3d, ClothSheet3d) {
    let tops: Vec<Vec3Fx> = (0..i32::from(rows)).map(|r| vec(20 * r, 100, 0)).collect();
    let sheet = ClothSheet3d {
        rows: (0..rows).map(|r| row(r, links, Vec3Fx::Z)).collect(),
        closed: false,
        feel,
    };
    (rows_from(&tops, links), sheet)
}

/// `rows` rows round the Y axis, half a unit from it. The first is in front, toward Z.
pub fn ring(rows: u16, links: u16, feel: ClothFeel3d) -> (SkeletonData3d, ClothSheet3d) {
    let out = |r: u16| {
        let (sin, cos) = Angle((1u32 << 31) / u32::from(rows) * u32::from(r) * 2).sin_cos();
        Vec3Fx::new(sin, Fx::ZERO, cos)
    };
    let top = |r: u16| out(r).scale(Fx::ratio(1, 2)).add(vec(0, 100, 0));
    let tops: Vec<Vec3Fx> = (0..rows).map(top).collect();
    let sheet = ClothSheet3d {
        rows: (0..rows).map(|r| row(r, links, out(r))).collect(),
        closed: true,
        feel,
    };
    (rows_from(&tops, links), sheet)
}

/// A character at `pos` that is turned about the Y axis.
pub fn at(pos: Vec3Fx, degrees: i32) -> Pose3d {
    Pose3d {
        pos: WorldPos3::ORIGIN.offset(pos),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(degrees)),
    }
}

pub fn still() -> Pose3d {
    at(Vec3Fx::ZERO, 0)
}

pub fn turned(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

/// What a state has for each point, as it is saved: the place and then the speed, 24 digits each.
pub fn saved_points(state: &impl serde::Serialize) -> Vec<[i64; 6]> {
    let saved = serde_json::to_value(state).unwrap();
    let three = |v: &serde_json::Value| [0, 1, 2].map(|i| v[i].as_i64().unwrap());
    let one = |p: &serde_json::Value| {
        let ([x, y, z], [u, v, w]) = (three(&p["at"]), three(&p["speed"]));
        [x, y, z, u, v, w]
    };
    saved["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(one)
        .collect()
}

/// Where the points are, in units.
pub fn places(state: &impl serde::Serialize) -> Vec<[f64; 3]> {
    let units = |p: &[i64; 6]| [0, 1, 2].map(|i| p[i] as f64 / f64::from(1 << 24));
    saved_points(state).iter().map(units).collect()
}

pub fn units(v: Vec3Fx) -> [f64; 3] {
    [v.x, v.y, v.z].map(|c| f64::from(c.0) / 65_536.0)
}

pub fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

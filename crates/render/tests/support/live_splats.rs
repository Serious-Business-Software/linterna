//! Clouds of splats that take light and follow bones, and pictures of them.
#![allow(dead_code)]

use assets3d::{
    SPLAT_WEIGHT, SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatBones3d, SplatCloudAsset3d,
    SplatExtras3d, SplatSkin3d,
};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, DrawSlice3d, Environment3d, Light3dKind, Pose3d,
    Projection3d, Sky3d, SplatCloud3dId, SplatLight3d, SplatPack, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

pub const SIZE: [u32; 2] = [160, 160];
pub const WHITE: Color = Color::Rgba(Rgba::new(255, 255, 255, 255));
/// A matrix that changes nothing, as a pack has it.
pub const STILL: [[u32; 4]; 3] = [[ONE, 0, 0, 0], [0, ONE, 0, 0], [0, 0, ONE, 0]];
pub const ONE: u32 = 0x3F80_0000;

/// A place or a direction in hundredths of a unit.
pub fn way(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

pub fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::ORIGIN.offset(way(x, y, z))
}

/// The size of a splat whose standard deviation is about `v`.
pub fn size(v: f32) -> u8 {
    ((v.ln() + 10.0) * 16.0).round() as u8
}

/// A splat at a place within 16 units of the cloud's middle, not turned.
pub fn splat(place: [f32; 3], size: [u8; 3], color: [u8; 4]) -> Splat3d {
    Splat3d {
        place: place.map(|v| ((v + 16.0) * 1024.0) as u16),
        left_out: 3,
        turn: [128; 3],
        size,
        color,
    }
}

/// A thin upright square of splats that faces z, `half` units from its middle to its sides, where `count` by `count` lie
/// one standard deviation apart.
pub fn wall(count: usize, half: f32, color: [u8; 4]) -> Vec<Splat3d> {
    let step = 2.0 * half / count as f32;
    let place = |i: usize| (i as f32 + 0.5) * step - half;
    let wide = size(step);
    let one = |i: usize| {
        let at = [place(i % count), place(i / count), 0.0];
        splat(at, [wide, wide, 16], color)
    };
    (0..count * count).map(one).collect()
}

/// A pack with one cloud, whose box is 1 unit to all sides, and which lives as long as the test.
pub fn pack(splats: Vec<Splat3d>, extras: &SplatExtras3d) -> SplatCloud3dId {
    let block = SplatBlock3d {
        origin: [(-16.0f32).to_bits(); 3],
        step: (1.0f32 / 1024.0).to_bits(),
    };
    let asset = SplatCloudAsset3d {
        blocks: vec![block; splats.len().div_ceil(SPLATS_IN_BLOCK)],
        splats,
    };
    raw_pack(asset.encode_with(extras).unwrap())
}

pub fn raw_pack(bytes: Vec<u8>) -> SplatCloud3dId {
    let blob: &'static [u8] = Vec::leak(bytes);
    let pack = Box::leak(Box::new(SplatPack {
        blobs: Vec::leak(vec![blob]),
        bounds: &[[[-65_536; 3], [65_536; 3]]],
    }));
    SplatCloud3dId { pack, index: 0 }
}

/// Bones that lie at the origin at rest, and for each splat the one that alone moves it.
pub fn skin(bones: usize, of: impl Iterator<Item = u8>) -> SplatExtras3d {
    let alone = |joint| SplatBones3d {
        joints: [joint, 0, 0, 0],
        weights: [0; 3],
    };
    SplatExtras3d {
        skin: Some(SplatSkin3d {
            from_rest: vec![STILL; bones],
            splats: of.map(alone).collect(),
        }),
        ..SplatExtras3d::default()
    }
}

/// Half of each of two bones.
pub fn both(a: u8, b: u8) -> SplatBones3d {
    SplatBones3d {
        joints: [a, b, 0, 0],
        weights: [SPLAT_WEIGHT / 2, 0, 0],
    }
}

pub fn moved(by: Vec3Fx) -> Affine3 {
    Affine3::from_trs(by, QuatFx::IDENTITY, Vec3Fx::ONE)
}

pub fn turned(axis: Vec3Fx, degrees: i32) -> Affine3 {
    let turn = QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees));
    Affine3::from_trs(Vec3Fx::ZERO, turn, Vec3Fx::ONE)
}

pub fn plain(cloud: SplatCloud3dId, pos: WorldPos3) -> DrawItem3d {
    DrawItem3d::SplatCloud {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        cloud,
        tint: Color::White,
        cast_shadows: false,
    }
}

/// The same with light, bones that [`push`] sets, or both.
pub fn live(cloud: SplatCloud3dId, pos: WorldPos3, light: Option<SplatLight3d>) -> DrawItem3d {
    DrawItem3d::LiveSplatCloud {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        cloud,
        tint: Color::White,
        light,
        skin_pose: DrawSlice3d::default(),
        cast_shadows: false,
    }
}

/// Adds a cloud that casts a shadow if told to, moved by bones if there are any.
pub fn push(list: &mut DrawList3d, id: u32, item: DrawItem3d, bones: &[Affine3], cast: bool) {
    let mut item = item;
    match &mut item {
        DrawItem3d::LiveSplatCloud {
            skin_pose,
            cast_shadows,
            ..
        } => {
            *cast_shadows = cast;
            if !bones.is_empty() {
                *skin_pose = list.alloc_skin_pose(bones);
            }
        }
        DrawItem3d::SplatCloud { cast_shadows, .. } => *cast_shadows = cast,
        other => panic!("{other:?}"),
    }
    list.push(id, item);
}

pub fn perspective() -> Projection3d {
    Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    }
}

/// Two units to either side of what it looks at.
pub fn flat() -> Projection3d {
    Projection3d::Orthographic {
        half_height: Fx::from_int(2),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    }
}

/// A camera at `eye` that looks along -z in front of black, with no light but that of lamps.
pub fn seen_from(eye: WorldPos3, projection: Projection3d) -> DrawList3d {
    let mut list = DrawList3d::new();
    let ahead = eye.offset(way(0, 0, -100));
    list.set_camera(Camera3d::look_at(eye, ahead, Vec3Fx::Y, projection));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::new(0, 0, 0, 255))),
        ambient_intensity: Fx::ZERO,
        tonemap: Tonemap3d::None,
        ..Environment3d::default()
    });
    list
}

pub fn sun(direction: Vec3Fx, shadows: bool) -> DrawItem3d {
    DrawItem3d::Light {
        kind: Light3dKind::Directional { direction },
        color: WHITE,
        intensity: Fx::from_int(2),
        shadows,
    }
}

pub fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// The most that any colour of any pixel differs, and how many pixels differ by more than `by`.
pub fn apart(a: &RgbaImage, b: &RgbaImage, by: u8) -> (u8, usize) {
    let pairs = a.pixels.iter().zip(&b.pixels);
    let off: Vec<u8> = pairs.map(|(a, b)| a.abs_diff(*b)).collect();
    let many = off.chunks(4).filter(|p| p.iter().any(|v| *v > by)).count();
    (off.iter().copied().max().unwrap_or(0), many)
}

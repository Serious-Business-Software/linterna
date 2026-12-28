//! Splats among other see-through things: glass inside a cloud covers only the splats behind it, and clouds that reach
//! into each other are in order.

use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Environment3d, Material3d, Pose3d, Primitive3d,
    Projection3d, Shading3d, Sky3d, SplatCloud3dId, SplatPack, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 160];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CLEAR: Rgba = Rgba::new(0, 0, 0, 255);
/// The size of a splat that is `exp(-2)` wide: 0.135 units, 0.38 out to where it ends.
const SMALL: [u8; 3] = [128; 3];

/// A place in hundredths of a unit.
fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

/// A splat at a place within 16 units of the cloud's middle.
fn splat(place: [f32; 3], size: [u8; 3], color: [u8; 4]) -> Splat3d {
    Splat3d {
        place: place.map(|v| ((v + 16.0) * 1024.0) as u16),
        left_out: 3,
        turn: [128; 3],
        size,
        color,
    }
}

fn asset(splats: Vec<Splat3d>) -> SplatCloudAsset3d {
    let block = SplatBlock3d {
        origin: [(-16.0f32).to_bits(); 3],
        step: (1.0f32 / 1024.0).to_bits(),
    };
    SplatCloudAsset3d {
        blocks: vec![block; splats.len().div_ceil(SPLATS_IN_BLOCK)],
        splats,
    }
}

/// A pack with one cloud, which lives as long as the test.
fn pack(splats: Vec<Splat3d>) -> SplatCloud3dId {
    raw_pack(asset(splats).encode().unwrap())
}

fn raw_pack(bytes: Vec<u8>) -> SplatCloud3dId {
    let blob: &'static [u8] = Vec::leak(bytes);
    let pack = Box::leak(Box::new(SplatPack {
        blobs: Vec::leak(vec![blob]),
        bounds: &[[[-65_536; 3], [65_536; 3]]],
    }));
    SplatCloud3dId { pack, index: 0 }
}

fn cloud(id: SplatCloud3dId, pos: WorldPos3) -> DrawItem3d {
    DrawItem3d::SplatCloud {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        cloud: id,
        tint: Color::White,
        cast_shadows: false,
    }
}

fn perspective() -> Projection3d {
    Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    }
}

fn environment() -> Environment3d {
    Environment3d {
        sky: Sky3d::Solid(Color::Rgba(CLEAR)),
        tonemap: Tonemap3d::None,
        ..Environment3d::default()
    }
}

/// A camera at `eye` that looks along -z, in front of black.
fn seen_from(eye: WorldPos3, projection: Projection3d) -> DrawList3d {
    let mut list = DrawList3d::new();
    let ahead = eye.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-1)));
    list.set_camera(Camera3d::look_at(eye, ahead, Vec3Fx::Y, projection));
    list.set_environment(environment());
    list
}

fn ahead() -> DrawList3d {
    seen_from(WorldPos3::ORIGIN, perspective())
}

/// A flat square across the picture, `z` hundredths of a unit away.
fn sheet(z: i32, color: Rgba) -> DrawItem3d {
    let alpha_mode = match color.a {
        255 => AlphaMode3d::Opaque,
        _ => AlphaMode3d::Blend,
    };
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos: at(0, 0, z),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::new(Fx::from_int(30), Fx::from_int(30), Fx::ratio(1, 50)),
        shape: Primitive3d::Box,
        material: Material3d {
            shading: Shading3d::Unlit,
            alpha_mode,
            ..Material3d::pbr(Color::Rgba(color))
        },
        cast_shadows: false,
    }
}

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

fn pixel(image: &RgbaImage, x: usize, y: usize) -> [u8; 3] {
    let [r, g, b, _] = image.pixel(x as u32, y as u32);
    [r, g, b]
}

/// A blue splat on the left, a unit behind the middle, and a red one on the right, a unit in front of it.
fn two_sides() -> SplatCloud3dId {
    pack(vec![
        splat([-1.0, 0.0, -1.0], SMALL, BLUE),
        splat([0.6, 0.0, 1.0], SMALL, RED),
    ])
}

/// Where the camera of [`ahead`] sees them, with the cloud 4 units away.
const LEFT: usize = 52;
const RIGHT: usize = 107;

#[test]
fn glass_inside_a_cloud_covers_only_what_is_behind_it() {
    let mut cap = Capturer::new().unwrap();
    let id = two_sides();
    let glass = Rgba::new(0, 255, 0, 128);
    let mut shot = |eye: WorldPos3, glass_z: i32| {
        let mut list = seen_from(eye, perspective());
        list.push(1, cloud(id, at(0, 0, -400)));
        list.push(2, sheet(glass_z, glass));
        let image = picture(&mut cap, &list);
        let covered = [LEFT, RIGHT].map(|x| pixel(&image, x, 80)[1] > 150);
        (covered, cap.composer().d3().splat_stats())
    };
    let origin = WorldPos3::ORIGIN;
    assert_eq!(shot(origin, -400).0, [true, false]);
    // Only the glass moves: nothing is sorted again, and it is still between the right splats.
    for (z, wanted) in [
        (-600, [false, false]),
        (-200, [true, true]),
        (-480, [true, false]),
    ] {
        let (covered, stats) = shot(origin, z);
        assert_eq!((covered, stats.sorts), (wanted, 0), "{z}");
    }
    // Only the camera moves, with the glass staying where it is.
    let (covered, stats) = shot(at(0, 0, 10), -400);
    assert_eq!((covered, stats.sorts, stats.draws), ([true, false], 0, 2));
}

#[test]
fn clouds_that_reach_into_each_other_are_in_order() {
    let mut cap = Capturer::new().unwrap();
    // Green splats on both sides, between the two of the first cloud.
    let green = pack(vec![
        splat([-0.8, 0.0, 0.0], SMALL, GREEN),
        splat([0.8, 0.0, 0.0], SMALL, GREEN),
    ]);
    let clouds = [
        cloud(two_sides(), at(0, 0, -400)),
        cloud(green, at(0, 0, -400)),
    ];
    for order in [[0, 1], [1, 0]] {
        let mut list = ahead();
        for (id, i) in (0..).zip(order) {
            list.push(id, clouds[i].clone());
        }
        let image = picture(&mut cap, &list);
        let [_, green, blue] = pixel(&image, LEFT, 80);
        assert!(
            green > 230 && blue < 130,
            "green covers blue: {green} {blue}"
        );
        let [red, green, _] = pixel(&image, RIGHT, 80);
        assert!(red > 230 && green < 130, "red covers green: {red} {green}");
    }
}

#[test]
fn many_things_inside_a_cloud_cost_a_bounded_number_of_draws() {
    let mut cap = Capturer::new().unwrap();
    let line = |i: usize| splat([0.0, 0.0, i as f32 / 100.0 - 2.0], SMALL, [255, 0, 0, 20]);
    let mut list = ahead();
    list.push(1, cloud(pack((0..300).map(line).collect()), at(0, 0, -400)));
    for i in 0..200 {
        list.push(2, sheet(-300 - i, Rgba::new(0, 255, 0, 3)));
    }
    let image = picture(&mut cap, &list);
    let stats = cap.composer().d3().splat_stats();
    assert_eq!(stats.splats, 300);
    assert!((20..=33).contains(&stats.draws), "{stats:?}");
    let [red, green, _] = pixel(&image, 80, 80);
    assert!(red > 100 && green > 60, "{red} {green}");
}

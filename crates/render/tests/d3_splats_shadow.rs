//! The shadows of splat clouds: where the sun puts them, wherever the camera is and whatever it draws.

use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d, Sky3d, SplatCloud3dId, SplatPack, Tonemap3d,
};
use game::render::Detail;
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 160];
const WHITE: Color = Color::Rgba(Rgba::new(255, 255, 255, 255));

/// A place in hundredths of a unit.
fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

/// A square of `count` by `count` splats two units wide, level, and thin.
fn plate(count: usize, alpha: u8) -> SplatCloud3dId {
    let step = 2.0 / count as f32;
    let place = |i: usize| ((i as f32 + 0.5) * step - 1.0 + 16.0) * 1024.0;
    // One standard deviation is the distance to the next splat.
    let size = ((step.ln() + 10.0) * 16.0) as u8;
    let splat = |i: usize| Splat3d {
        place: [place(i % count) as u16, 16_384, place(i / count) as u16],
        left_out: 3,
        turn: [128; 3],
        size: [size, 32, size],
        color: [60, 90, 200, alpha],
    };
    let block = SplatBlock3d {
        origin: [(-16.0f32).to_bits(); 3],
        step: (1.0f32 / 1024.0).to_bits(),
    };
    let asset = SplatCloudAsset3d {
        blocks: vec![block; (count * count).div_ceil(SPLATS_IN_BLOCK)],
        splats: (0..count * count).map(splat).collect(),
    };
    let blob: &'static [u8] = Vec::leak(asset.encode().unwrap());
    let pack = Box::leak(Box::new(SplatPack {
        blobs: Vec::leak(vec![blob]),
        bounds: &[[[-65_536, -6_553, -65_536], [65_536, 6_553, 65_536]]],
    }));
    SplatCloud3dId { pack, index: 0 }
}

fn cloud(id: SplatCloud3dId, pos: WorldPos3, cast_shadows: bool) -> DrawItem3d {
    DrawItem3d::SplatCloud {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        cloud: id,
        tint: Color::White,
        cast_shadows,
    }
}

fn sun(direction: Vec3Fx, shadows: bool) -> DrawItem3d {
    DrawItem3d::Light {
        kind: Light3dKind::Directional { direction },
        color: WHITE,
        intensity: Fx::from_int(2),
        shadows,
    }
}

const DOWN: Vec3Fx = Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::ZERO);

/// A white floor at y = 0 that `eye` sees around `target`, and a sun.
fn floor(eye: WorldPos3, target: WorldPos3, sun: DrawItem3d) -> DrawList3d {
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let up = Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-1));
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(eye, target, up, projection));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::new(0, 0, 0, 255))),
        ambient_intensity: Fx::ratio(1, 10),
        tonemap: Tonemap3d::None,
        ..Environment3d::default()
    });
    list.push(1, sun);
    list.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: at(0, -10, 0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(20), Fx::ratio(1, 5), Fx::from_int(20)),
            shape: Primitive3d::Box,
            material: Material3d::pbr(WHITE),
            cast_shadows: true,
        },
    );
    list
}

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

fn bright(image: &RgbaImage, x: u32, y: u32) -> u8 {
    image.pixel(x, y)[0]
}

/// How many pixels are at least a third darker in `image` than in `without`.
fn darker(image: &RgbaImage, without: &RgbaImage) -> usize {
    let all = (0..SIZE[1]).flat_map(|y| (0..SIZE[0]).map(move |x| (x, y)));
    all.filter(|&(x, y)| u32::from(bright(image, x, y)) * 3 < u32::from(bright(without, x, y)) * 2)
        .count()
}

#[test]
fn a_cloud_behind_the_camera_keeps_its_shadow() {
    let mut cap = Capturer::new().unwrap();
    // The camera looks down from 4 units, and the cloud is above it.
    let mut list = floor(at(0, 400, 0), at(0, 0, 0), sun(DOWN, true));
    let lit = picture(&mut cap, &list);
    let id = plate(30, 255);
    list.push(3, cloud(id, at(0, 600, 0), true));
    let shaded = picture(&mut cap, &list);
    assert_eq!(
        cap.composer().d3().splat_stats().splats,
        0,
        "none is in the picture"
    );
    // Two units of a floor 4 units away are 69 pixels.
    let count = darker(&shaded, &lit);
    assert!((3_800..6_500).contains(&count), "{count}");
    assert!(bright(&shaded, 80, 80) < bright(&lit, 80, 80) / 2);
    assert_eq!(bright(&shaded, 10, 80), bright(&lit, 10, 80));
}

#[test]
fn a_shadow_does_not_move_with_the_camera() {
    let mut cap = Capturer::new().unwrap();
    let slanted = Vec3Fx::new(Fx::ONE, Fx::from_int(-1), Fx::ZERO);
    let id = plate(30, 255);
    // The cloud is 2 units up and 2 to the left, so its shadow is around the origin.
    let place = at(-200, 200, 0);
    for (eye, seen) in [(at(0, 150, 0), false), (at(0, 700, 0), true)] {
        let mut list = floor(eye, at(0, 0, 0), sun(slanted, true));
        let lit = picture(&mut cap, &list);
        list.push(3, cloud(id, place, true));
        let shaded = picture(&mut cap, &list);
        assert_eq!(cap.composer().d3().splat_stats().splats > 0, seen);
        assert!(bright(&shaded, 80, 80) < bright(&lit, 80, 80) / 2, "{seen}");
    }
}

#[test]
fn faint_clouds_and_those_told_not_to_cast_nothing() {
    let mut cap = Capturer::new().unwrap();
    let mut shot = |id, cast| {
        let mut list = floor(at(0, 400, 0), at(0, 0, 0), sun(DOWN, true));
        list.push(3, cloud(id, at(0, 600, 0), cast));
        picture(&mut cap, &list)
    };
    let lit = shot(plate(30, 255), false);
    assert_eq!(darker(&shot(plate(30, 40), true), &lit), 0);
    assert!(darker(&shot(plate(30, 255), true), &lit) > 0);
}

#[test]
fn a_big_cloud_casts_the_shadow_of_its_largest_splats_without_holes() {
    let mut cap = Capturer::new().unwrap();
    // More than cast a shadow.
    let id = plate(300, 255);
    let mut counts = Vec::new();
    for detail in Detail::ALL {
        cap.composer().set_detail(detail);
        let mut list = floor(at(0, 400, 0), at(0, 0, 0), sun(DOWN, true));
        let lit = picture(&mut cap, &list);
        list.push(3, cloud(id, at(0, 600, 0), true));
        let shaded = picture(&mut cap, &list);
        for (x, y) in [(80, 80), (60, 60), (100, 60), (60, 100), (100, 100)] {
            assert!(
                bright(&shaded, x, y) < bright(&lit, x, y) / 2,
                "{detail:?} {x} {y}"
            );
        }
        counts.push(darker(&shaded, &lit));
    }
    let (most, least) = (counts.iter().max().unwrap(), counts.iter().min().unwrap());
    assert!(least * 10 > most * 8, "{counts:?}");
}

#[test]
fn a_cloud_draws_without_a_sun_or_shadows() {
    let mut cap = Capturer::new().unwrap();
    let id = plate(30, 255);
    let mut seen = Vec::new();
    for lamp in [
        sun(DOWN, true),
        sun(DOWN, false),
        cloud(id, at(0, 50_000, 0), true),
    ] {
        let mut list = floor(at(0, 400, 0), at(0, 0, 0), lamp);
        let without = picture(&mut cap, &list);
        list.push(3, cloud(id, at(0, 100, 0), true));
        let image = picture(&mut cap, &list);
        assert_ne!(without.pixels, image.pixels);
        // Splats bring their own light with them.
        let [r, g, b, _] = image.pixel(80, 80);
        seen.push([r, g, b]);
    }
    assert!(seen.iter().all(|c| *c == seen[0]), "{seen:?}");
    let blue = seen[0][2].abs_diff(200);
    assert!(blue <= 3, "{seen:?}");
}

#[test]
fn every_camera_of_a_split_screen_sees_the_shadow() {
    let mut cap = Capturer::new().unwrap();
    let mut list = floor(at(0, 400, 0), at(0, 0, 0), sun(DOWN, true));
    let mut cameras = [*list.cameras().first().unwrap(); 2];
    for (i, camera) in (0..).zip(&mut cameras) {
        camera.viewport.x = Fx::ratio(i, 2);
        camera.viewport.w = Fx::ratio(1, 2);
    }
    list.set_camera(cameras[0]);
    list.add_camera(cameras[1]);
    let lit = picture(&mut cap, &list);
    list.push(3, cloud(plate(30, 255), at(0, 600, 0), true));
    let shaded = picture(&mut cap, &list);
    for x in [40, 120] {
        assert!(bright(&shaded, x, 80) < bright(&lit, x, 80) / 2, "{x}");
    }
}

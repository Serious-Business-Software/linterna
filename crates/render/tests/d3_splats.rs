//! Clouds of Gaussian splats in the picture: their colour, size and place, behind and before other things, for every
//! camera and level of detail, and files that cannot be read.

use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Environment3d, Fog3d, Light3dKind, Material3d,
    Pose3d, Primitive3d, Projection3d, Shading3d, Sky3d, SplatCloud3dId, SplatPack, Tonemap3d,
};
use game::render::{Detail, Viewport};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 160];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
/// Red before blue and blue before red, half a pixel from the middle, where a little of the farther one shows.
const NEAR_RED: [u8; 3] = [254, 0, 18];
const NEAR_BLUE: [u8; 3] = [18, 0, 254];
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

fn close(found: [u8; 3], wanted: [u8; 3], by: u8) {
    let near = found.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= by);
    assert!(near, "{found:?} is not {wanted:?}");
}

/// The width and height of what is not black.
fn extent(image: &RgbaImage) -> [usize; 2] {
    let lit = |x: usize, y: usize| pixel(image, x, y).iter().any(|v| *v > 40);
    let (w, h) = (image.width as usize, image.height as usize);
    [
        (0..w).filter(|&x| (0..h).any(|y| lit(x, y))).count(),
        (0..h).filter(|&y| (0..w).any(|x| lit(x, y))).count(),
    ]
}

#[test]
fn a_splat_has_its_colour_in_its_middle_and_fades() {
    let mut cap = Capturer::new().unwrap();
    let mut list = ahead();
    let id = pack(vec![splat([0.0; 3], SMALL, [200, 120, 40, 255])]);
    list.push(1, cloud(id, at(0, 0, -300)));
    let image = picture(&mut cap, &list);
    close(pixel(&image, 80, 80), [200, 120, 40], 3);
    // One standard deviation is 0.1353 / 3 of a unit of 138.6 pixels: 6.25. The middle of the pixel is 6.5 away, where
    // 0.583 is left, in linear light.
    let faded = |v: f32| ((v / 255.0).powf(2.2) * 0.583).powf(1.0 / 2.2) * 255.0;
    let wanted = [200.0, 120.0, 40.0].map(|v| faded(v) as u8);
    close(pixel(&image, 86, 80), wanted, 4);
    close(pixel(&image, 80, 73), wanted, 4);
    assert_eq!(pixel(&image, 100, 80), [0; 3]);
    let [wide, tall] = extent(&image);
    assert!(
        wide.abs_diff(tall) <= 1 && (24..=36).contains(&wide),
        "{wide} {tall}"
    );
}

#[test]
fn shape_turn_and_scale_are_seen_with_both_kinds_of_camera() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(vec![splat([0.0; 3], [144, 112, 112], RED)]);
    let flat = Projection3d::Orthographic {
        half_height: Fx::ratio(1_732, 1_000),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let quarter = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(90));
    let mut seen = Vec::new();
    for projection in [perspective(), flat] {
        let mut draw = |rot, scale| {
            let mut list = seen_from(WorldPos3::ORIGIN, projection);
            let mut item = cloud(id, at(0, 0, -300));
            if let DrawItem3d::SplatCloud { pose, scale: s, .. } = &mut item {
                (pose.rot, *s) = (rot, scale);
            }
            list.push(1, item);
            extent(&picture(&mut cap, &list))
        };
        let [wide, tall] = draw(QuatFx::IDENTITY, Vec3Fx::ONE);
        // exp(1) and exp(-1) times as wide as the splat above.
        assert!(wide > 5 * tall, "{wide} {tall}");
        let turned = draw(quarter, Vec3Fx::ONE);
        assert!(
            turned[0].abs_diff(tall) <= 1 && turned[1].abs_diff(wide) <= 1,
            "{turned:?}"
        );
        // A scale is along the cloud's own axes, whichever way it is turned.
        let long = Vec3Fx::new(Fx::ONE, Fx::from_int(3), Fx::ONE);
        let scaled = draw(quarter, long);
        assert!(
            scaled[0] > 2 * turned[0] && scaled[1].abs_diff(turned[1]) <= 2,
            "{scaled:?}"
        );
        seen.push([wide, tall]);
    }
    // The two cameras agree at three units.
    let [a, b] = [seen[0], seen[1]];
    assert!(
        a[0].abs_diff(b[0]) <= 2 && a[1].abs_diff(b[1]) <= 1,
        "{seen:?}"
    );
}

#[test]
fn the_nearer_splat_covers_the_farther_from_both_sides() {
    let mut cap = Capturer::new().unwrap();
    // In the file in either order, a red one in front of a blue one.
    for swap in [false, true] {
        let mut splats = vec![
            splat([0.0, 0.0, 1.0], SMALL, RED),
            splat([0.0, 0.0, -1.0], SMALL, BLUE),
        ];
        if swap {
            splats.reverse();
        }
        let mut list = ahead();
        let id = pack(splats);
        list.push(1, cloud(id, at(0, 0, -400)));
        close(pixel(&picture(&mut cap, &list), 80, 80), NEAR_RED, 3);
        let mut behind = ahead();
        let mut item = cloud(id, at(0, 0, -400));
        if let DrawItem3d::SplatCloud { pose, .. } = &mut item {
            pose.rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(180));
        }
        behind.push(1, item);
        close(pixel(&picture(&mut cap, &behind), 80, 80), NEAR_BLUE, 3);
    }
}

#[test]
fn solid_things_hide_splats_and_splats_tint_and_fog_like_the_rest() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(vec![splat([0.0; 3], SMALL, [255; 4])]);
    let mut list = ahead();
    let mut item = cloud(id, at(0, 0, -300));
    if let DrawItem3d::SplatCloud { tint, .. } = &mut item {
        *tint = Color::Rgba(Rgba::new(0, 255, 0, 255));
    }
    list.push(1, item);
    close(pixel(&picture(&mut cap, &list), 80, 80), [0, 255, 0], 3);
    let mut fogged = list.clone();
    fogged.set_environment(Environment3d {
        fog: Some(Fog3d {
            color: Color::Rgba(Rgba::new(255, 0, 0, 255)),
            density: Fx::from_int(50),
            start_dist: Fx::ZERO,
            height_falloff: Fx::ZERO,
        }),
        ..environment()
    });
    close(pixel(&picture(&mut cap, &fogged), 80, 80), [255, 0, 0], 3);
    list.push(2, sheet(-400, Rgba::new(0, 0, 90, 255)));
    close(pixel(&picture(&mut cap, &list), 80, 80), [0, 255, 0], 3);
    list.push(3, sheet(-200, Rgba::new(90, 0, 0, 255)));
    close(pixel(&picture(&mut cap, &list), 80, 80), [90, 0, 0], 3);
}

#[test]
fn every_camera_sorts_for_itself() {
    let mut cap = Capturer::new().unwrap();
    let splats = vec![
        splat([0.0, 0.0, 1.0], SMALL, RED),
        splat([0.0, 0.0, -1.0], SMALL, BLUE),
    ];
    let id = pack(splats);
    let mut list = DrawList3d::new();
    list.set_environment(environment());
    let half = |right: bool| Viewport {
        x: Fx::ratio(i32::from(right), 2),
        w: Fx::ratio(1, 2),
        ..Viewport::FULL
    };
    for (right, z) in [(false, 400), (true, -400)] {
        let mut camera =
            Camera3d::look_at(at(0, 0, z), WorldPos3::ORIGIN, Vec3Fx::Y, perspective());
        camera.viewport = half(right);
        list.add_camera(camera);
    }
    list.push(1, cloud(id, WorldPos3::ORIGIN));
    // A second cloud under the same draw id, off to the side.
    let green = pack(vec![splat([0.0; 3], SMALL, GREEN)]);
    list.push(1, cloud(green, at(0, 100, 0)));
    for _ in 0..2 {
        let image = picture(&mut cap, &list);
        close(pixel(&image, 40, 80), NEAR_RED, 3);
        close(pixel(&image, 120, 80), NEAR_BLUE, 3);
        close(pixel(&image, 40, 45), [0, 255, 0], 3);
        close(pixel(&image, 120, 45), [0, 255, 0], 3);
    }
    // Four orders, and in the second picture none was made again.
    let stats = cap.composer().d3().splat_stats();
    assert_eq!((stats.sorts, stats.splats), (0, 6));
}

#[test]
fn a_draw_id_can_change_its_cloud_and_a_cloud_can_come_back() {
    let mut cap = Capturer::new().unwrap();
    let lists = [RED, GREEN].map(|color| {
        let mut list = ahead();
        // Of other sizes, so that an order of one is wrong for the other.
        let count = 1 + usize::from(color == GREEN) * 300;
        let id = pack(vec![splat([0.0; 3], SMALL, color); count]);
        list.push(1, cloud(id, at(0, 0, -300)));
        list
    });
    for (list, wanted) in [(0, [255, 0, 0]), (1, [0, 255, 0]), (0, [255, 0, 0])] {
        close(pixel(&picture(&mut cap, &lists[list]), 80, 80), wanted, 3);
        picture(&mut cap, &ahead());
    }
}

#[test]
fn every_level_of_detail_covers_the_same_place() {
    let mut cap = Capturer::new().unwrap();
    // More than the lowest level draws, on a wall.
    let count = 130_000;
    let wall = |i: usize| {
        let (x, y) = (i % 361, i / 361);
        splat(
            [x as f32 / 120.0 - 1.5, y as f32 / 120.0 - 1.5, 0.0],
            [80; 3],
            GREEN,
        )
    };
    let mut list = ahead();
    list.push(
        1,
        cloud(pack((0..count).map(wall).collect()), at(0, 0, -300)),
    );
    let mut drawn = Vec::new();
    for detail in Detail::ALL {
        cap.composer().set_detail(detail);
        let image = picture(&mut cap, &list);
        for (x, y) in [(80, 80), (30, 80), (130, 100)] {
            close(pixel(&image, x, y), [0, 255, 0], 12);
        }
        drawn.push(cap.composer().d3().splat_stats().splats);
    }
    assert_eq!(drawn[0], count as u32);
    assert!(drawn[3] <= 100_000, "{drawn:?}");
}

#[test]
fn a_file_that_cannot_be_read_draws_nothing_and_hurts_nothing() {
    let mut cap = Capturer::new().unwrap();
    let good = pack(vec![splat([0.0; 3], SMALL, RED)]);
    let bytes = asset(vec![splat([0.0; 3], SMALL, RED); 300])
        .encode()
        .unwrap();
    let mut wrong = bytes.clone();
    let middle = wrong.len() / 2;
    wrong[middle] ^= 0x55;
    let bad = [
        raw_pack(Vec::new()),
        raw_pack(b"not a cloud".to_vec()),
        raw_pack(bytes[..bytes.len() - 9].to_vec()),
        raw_pack(wrong),
        SplatCloud3dId { index: 7, ..good },
    ];
    let mut list = ahead();
    for (i, id) in (0..).zip(bad) {
        list.push(i, cloud(id, at(0, 0, -300)));
    }
    assert_eq!(
        picture(&mut cap, &list).pixels,
        picture(&mut cap, &ahead()).pixels
    );
    list.push(9, cloud(good, at(0, 0, -300)));
    close(pixel(&picture(&mut cap, &list), 80, 80), [255, 0, 0], 3);
}

#[test]
fn strange_places_and_scales_are_drawn_safely() {
    let mut cap = Capturer::new().unwrap();
    let huge = splat([0.0; 3], [255; 3], [255, 0, 0, 40]);
    let id = pack(vec![huge, splat([1.0, 0.0, 0.0], [0; 3], BLUE)]);
    let mut list = ahead();
    let far = WorldPos3 {
        chunk: [i32::MAX; 3],
        local: [Fx(i32::MIN); 3],
    };
    let mut n = 0;
    for pos in [WorldPos3::ORIGIN, at(0, 0, -10), at(0, 0, 5_000), far] {
        for scale in [Fx::ZERO, Fx(1), Fx(i32::MAX), Fx(i32::MIN)] {
            let mut item = cloud(id, pos);
            if let DrawItem3d::SplatCloud { scale: s, .. } = &mut item {
                *s = Vec3Fx::new(scale, Fx::ONE, scale);
            }
            list.push(n, item);
            n += 1;
        }
    }
    picture(&mut cap, &list);
    let mut after = ahead();
    after.push(
        1,
        cloud(pack(vec![splat([0.0; 3], SMALL, RED)]), at(0, 0, -300)),
    );
    close(pixel(&picture(&mut cap, &after), 80, 80), [255, 0, 0], 3);
}

#[test]
fn a_cloud_looks_the_same_far_from_the_origin() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(vec![
        splat([0.0; 3], SMALL, [200, 120, 40, 255]),
        splat([0.3, 0.2, -0.5], [120, 90, 130], BLUE),
    ]);
    let mut shot = |origin: WorldPos3| {
        let mut list = seen_from(origin, perspective());
        let ahead = Vec3Fx::new(Fx::ratio(1, 3), Fx::ZERO, Fx::from_int(-3));
        list.push(1, cloud(id, origin.offset(ahead)));
        picture(&mut cap, &list).pixels
    };
    let far = WorldPos3 {
        chunk: [40_000, -7, 12_345],
        local: [Fx::ZERO; 3],
    };
    assert!(shot(WorldPos3::ORIGIN) == shot(far));
}

#[test]
fn a_game_without_splats_makes_no_pipeline() {
    let mut cap = Capturer::new().unwrap();
    let mut list = ahead();
    list.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::ZERO),
            },
            color: Color::White,
            intensity: Fx::ONE,
            shadows: true,
        },
    );
    list.push(2, sheet(-400, Rgba::new(0, 0, 90, 120)));
    let before = picture(&mut cap, &list).pixels;
    assert!(!cap.composer().d3().has_splat_pipelines());
    let mut splats = list.clone();
    splats.push(
        3,
        cloud(pack(vec![splat([0.0; 3], SMALL, RED)]), at(0, 0, -300)),
    );
    assert!(picture(&mut cap, &splats).pixels != before);
    assert!(cap.composer().d3().has_splat_pipelines());
    assert!(
        picture(&mut cap, &list).pixels == before,
        "and the same after"
    );
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn splats_draw_with_opengl_es() {
    let gpu = match render::gpu::Gpu::new_gles() {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("splats_draw_with_opengl_es: skipped: {e:#}");
            return;
        }
    };
    let mut cap = Capturer::with_gpu(gpu);
    let mut splats = vec![
        splat([0.0, 0.0, 1.0], SMALL, RED),
        splat([0.0, 0.0, -1.0], SMALL, BLUE),
    ];
    // Enough for a second row of the texture.
    splats.extend(vec![splat([0.0, 0.0, -2.0], SMALL, GREEN); 2_500]);
    let mut list = ahead();
    list.push(1, cloud(pack(splats), at(0, 0, -400)));
    close(pixel(&picture(&mut cap, &list), 80, 80), [254, 0, 0], 20);
}

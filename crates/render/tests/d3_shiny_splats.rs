//! Clouds of splats with gloss shine as meshes of the same material do, and those without look as they did.

mod support {
    pub mod live_splats;
}
use assets3d::{Splat3d, SplatExtras3d, SplatFacing3d, SplatShine3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::d3::{
    DrawItem3d, DrawList3d, Environment3d, Light3dKind, Lighting3d, Material3d, Pose3d,
    Primitive3d, Sky3d, SplatCloud3dId, SplatGloss3d, SplatLight3d, Tonemap3d,
};
use game::{Color, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;
use support::live_splats::*;

const COLOR: [u8; 4] = [170, 110, 60, 255];

/// A ball one unit in radius, of small round splats on its surface that are said to face outwards.
fn ball(sure: u8) -> SplatCloud3dId {
    let count = 12_000;
    let ways: Vec<[f32; 3]> = (0..count)
        .map(|i| {
            let z = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
            let (sin, cos) = (i as f32 * 2.399_963).sin_cos();
            let r = (1.0 - z * z).sqrt();
            [r * cos, r * sin, z]
        })
        .collect();
    let facing = |n: &[f32; 3]| {
        let sum: f32 = n.iter().map(|v| v.abs()).sum();
        let [x, y] = [n[0] / sum, n[1] / sum];
        let around = match n[2] < 0.0 {
            true => [(1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y)],
            false => [x, y],
        };
        SplatFacing3d {
            around: around.map(|v| ((v * 127.0).round() + 128.0) as u8),
            sure,
        }
    };
    let extras = SplatExtras3d {
        facings: ways.iter().map(facing).collect(),
        ..SplatExtras3d::default()
    };
    let splats: Vec<Splat3d> = ways
        .iter()
        .map(|n| splat(*n, [size(0.02); 3], COLOR))
        .collect();
    pack(splats, &extras)
}

fn gloss(rough: i32, metal: i32) -> SplatGloss3d {
    SplatGloss3d::Even {
        roughness: Fx::ratio(rough, 255),
        metallic: Fx::ratio(metal, 255),
    }
}

fn shiny(id: SplatCloud3dId, gloss: SplatGloss3d) -> DrawItem3d {
    let light = SplatLight3d {
        gloss,
        ..SplatLight3d::default()
    };
    live(id, at(0, 0, -300), Some(light))
}

fn mesh(rough: i32, metal: i32) -> DrawItem3d {
    let [r, g, b, a] = COLOR;
    let mut material = Material3d::pbr(Color::Rgba(Rgba::new(r, g, b, a)));
    (material.roughness, material.metallic) = (rough as u8, metal as u8);
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos: at(0, 0, -300),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::splat(Fx::from_int(2)),
        shape: Primitive3d::Sphere,
        material,
        cast_shadows: false,
    }
}

fn dark() -> DrawList3d {
    seen_from(at(0, 0, 0), perspective())
}

fn bulb(x: i32, y: i32, z: i32, power: i32) -> DrawItem3d {
    DrawItem3d::Light {
        kind: Light3dKind::Point {
            pos: at(x, y, z),
            range: Fx::from_int(20),
        },
        color: WHITE,
        intensity: Fx::ratio(power, 10),
        shadows: false,
    }
}

fn torch() -> DrawItem3d {
    DrawItem3d::Light {
        kind: Light3dKind::Spot {
            pos: at(150, 150, 0),
            direction: way(-150, -150, -300),
            range: Fx::from_int(20),
            inner_cone: Angle::from_degrees(30),
            outer_cone: Angle::from_degrees(40),
        },
        color: WHITE,
        intensity: Fx::from_int(8),
        shadows: false,
    }
}

fn shot(cap: &mut Capturer, scene: &DrawList3d, item: DrawItem3d) -> RgbaImage {
    let mut list = scene.clone();
    list.push(9, item);
    picture(cap, &list)
}

/// The middle of the brightest pixels and how bright they are, from the mean of blocks of 5 by 5.
fn highlight(image: &RgbaImage) -> ([i32; 2], i32) {
    let block = |x: u32, y: u32| {
        let around = (0..25).map(|i| i32::from(image.pixel(x + i % 5, y + i / 5)[1]));
        around.sum::<i32>() / 25
    };
    let places = (0..150).flat_map(|y| (0..150).map(move |x| (x, y)));
    let most = places.clone().map(|(x, y)| block(x, y)).max().unwrap();
    let top: Vec<_> = places
        .filter(|&(x, y)| block(x, y) >= most - 2)
        .map(|(x, y)| [x as i32, y as i32])
        .collect();
    let mean = |k: usize| top.iter().map(|p| p[k]).sum::<i32>() / top.len() as i32;
    ([mean(0), mean(1)], most)
}

#[test]
fn lamps_shine_in_it_where_and_as_strongly_as_in_a_mesh() {
    let mut cap = Capturer::new().unwrap();
    let id = ball(255);
    let sunny = |power: i32| DrawItem3d::Light {
        kind: Light3dKind::Directional {
            direction: way(-100, -100, -100),
        },
        color: WHITE,
        intensity: Fx::ratio(power, 10),
        shadows: false,
    };
    for (i, lamp) in [sunny(12), bulb(150, 150, -100, 40), torch()]
        .into_iter()
        .enumerate()
    {
        for (rough, metal) in [(90, 0), (130, 0), (140, 255)] {
            let mut scene = dark();
            scene.push(1, lamp.clone());
            let found = shot(&mut cap, &scene, shiny(id, gloss(rough, metal)));
            let wanted = shot(&mut cap, &scene, mesh(rough, metal));
            let matt = shot(&mut cap, &scene, shiny(id, SplatGloss3d::Matt));
            let [(place, power), (there, as_mesh), (_, dull)] =
                [&found, &wanted, &matt].map(highlight);
            let off = [0, 1].map(|k| (place[k] - there[k]).abs());
            let say = format!("{i} {rough} {metal}: {place:?} {power} {there:?} {as_mesh} {dull}");
            assert!(off.iter().all(|v| *v <= 3), "{say}");
            assert!((power - as_mesh).abs() <= as_mesh / 8, "{say}");
            assert!(as_mesh < 250 && power > dull + 12, "{say}");
        }
    }
}

#[test]
fn the_sky_is_mirrored_as_in_a_mesh() {
    let mut cap = Capturer::new().unwrap();
    let id = ball(255);
    let rgb = |r, g, b| Color::Rgba(Rgba::new(r, g, b, 255));
    let mut scene = dark();
    scene.set_environment(Environment3d {
        sky: Sky3d::Gradient {
            zenith: rgb(60, 120, 220),
            horizon: rgb(230, 200, 160),
            nadir: rgb(40, 30, 20),
        },
        ambient_intensity: Fx::ratio(1, 2),
        tonemap: Tonemap3d::None,
        ..Environment3d::default()
    });
    // A light that reaches nothing: without any, everything has the same stand-in.
    let mut far = bulb(0, 9_000, 0, 1);
    if let DrawItem3d::Light { kind, .. } = &mut far {
        *kind = Light3dKind::Point {
            pos: at(0, 9_000, 0),
            range: Fx::ONE,
        };
    }
    scene.push(1, far);
    for (rough, metal) in [(80, 255), (150, 255), (80, 0)] {
        let found = shot(&mut cap, &scene, shiny(id, gloss(rough, metal)));
        let wanted = shot(&mut cap, &scene, mesh(rough, metal));
        for y in (45..=115).step_by(10) {
            let [splats, solid] = [&found, &wanted].map(|image| image.pixel(80, y));
            let near = (0..3).all(|k| splats[k].abs_diff(solid[k]) <= 14);
            assert!(near, "{rough} {metal} {y}: {splats:?} {solid:?}");
        }
    }
}

#[test]
fn a_light_straight_behind_it_is_no_flash() {
    let mut cap = Capturer::new().unwrap();
    let id = ball(255);
    let mut scene = seen_from(at(0, 0, 0), flat());
    scene.push(1, sun(way(0, 0, 100), false));
    let found = shot(&mut cap, &scene, shiny(id, gloss(60, 0)));
    let green = found.pixels.chunks(4).map(|p| p[1]);
    // Only the rim, whose splats show a little of both sides, takes any of it.
    assert!(green.clone().any(|v| v > 0) && green.max() < Some(90));
    assert!(found.pixel(80, 80)[1] < 5);
}

#[test]
fn an_old_pack_is_matt() {
    let mut cap = Capturer::new().unwrap();
    let id = ball(255);
    let mut scene = dark();
    scene.push(1, bulb(150, 150, -100, 20));
    let [old, matt] = [SplatLight3d::default().gloss, SplatGloss3d::Matt]
        .map(|gloss| shot(&mut cap, &scene, shiny(id, gloss)));
    assert!(old.pixels == matt.pixels);
}

#[test]
fn each_splat_has_the_gloss_that_its_pack_gives_it() {
    let mut cap = Capturer::new().unwrap();
    let shine = |i: usize, rough: u8| SplatShine3d {
        rough: if i % 40 < 20 { rough } else { 255 },
        metal: 0,
    };
    let of = |shines: Vec<SplatShine3d>| {
        let extras = SplatExtras3d {
            shines,
            ..SplatExtras3d::default()
        };
        pack(wall(40, 1.0, COLOR), &extras)
    };
    let half = of((0..1_600).map(|i| shine(i, 80)).collect());
    let without = of(Vec::new());
    let mut scene = dark();
    scene.push(1, bulb(0, 0, 0, 20));
    let mut sides = |id, gloss| {
        let image = shot(&mut cap, &scene, shiny(id, gloss));
        [74, 86].map(|x| image.pixel(x, 80)[1])
    };
    let own = sides(half, SplatGloss3d::Packed);
    let all = sides(without, gloss(80, 0));
    let rough = sides(without, gloss(255, 0));
    let matt = sides(half, SplatGloss3d::Matt);
    assert_eq!(own, [all[0], rough[1]]);
    assert!(own[0] > own[1] + 30, "{own:?}");
    assert_eq!(matt, sides(without, SplatGloss3d::Packed));
    assert_eq!(sides(half, gloss(80, 0)), all);
}

#[test]
fn what_faces_no_way_stays_matt() {
    let mut cap = Capturer::new().unwrap();
    let id = ball(0);
    let mut scene = dark();
    scene.push(1, bulb(150, 150, -100, 20));
    let [shiny, matt] =
        [gloss(60, 0), SplatGloss3d::Matt].map(|g| shot(&mut cap, &scene, shiny(id, g)));
    assert!(apart(&shiny, &matt, 1).0 <= 1);
}

#[test]
fn many_lights_shine_in_it_too() {
    let mut cap = Capturer::new().unwrap();
    let id = ball(255);
    let mut scene = dark();
    scene.push(1, bulb(150, 150, -100, 20));
    let few = shot(&mut cap, &scene, shiny(id, gloss(90, 0)));
    scene.set_lighting(Lighting3d::LIGHTS_ONLY);
    let many = shot(&mut cap, &scene, shiny(id, gloss(90, 0)));
    assert!(apart(&few, &many, 1).0 <= 1);
}

#[test]
fn a_highlight_moves_as_bones_turn_the_cloud() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(wall(40, 1.0, COLOR), &skin(1, (0..1_600).map(|_| 0)));
    let mut scene = dark();
    scene.push(1, bulb(0, 0, 0, 20));
    let mut middle = |bone: Affine3| {
        let mut list = scene.clone();
        push(&mut list, 9, shiny(id, gloss(60, 0)), &[bone], false);
        i32::from(picture(&mut cap, &list).pixel(80, 80)[1])
    };
    // The lamp is at the camera, so the wall mirrors it only when it faces it.
    let [facing, turned_away] = [0, 40].map(|d| middle(turned(Vec3Fx::Y, d)));
    assert!(facing > turned_away + 45, "{facing} {turned_away}");
}

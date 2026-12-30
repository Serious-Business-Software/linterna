//! Measures what light and bones cost a cloud of Gaussian splats, without a window.
//!
//! It needs `--features d3` and does not compile without it.
//!
//! `cargo run --release -p render --features d3 --example splats_lit_posed` prints a table. With a path for a PNG behind
//! it, it draws a picture instead: one cloud three times, in the colours of its file, in the light of the scene, and
//! posed as well.

use anyhow::{Context, Result};
use assets3d::{
    SPLAT_WEIGHT, SplatBones3d, SplatCloudAsset3d, SplatExtras3d, SplatFacing3d, SplatSkin3d,
};
use devtools::splat_convert::{SplatSettings, SplatUp, convert};
use devtools::splat_facings::facings;
use devtools::splat_ply::PlySplat;
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, DrawSlice3d, Environment3d, Light3dKind, Material3d, Pose3d,
    Primitive3d, Projection3d, Sky3d, SplatCloud3dId, SplatGloss3d, SplatLight3d, SplatPack,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::splat_order::SplatPlaces;
use render::d3::splat_pose::from_capture;
use std::time::Instant;

const FRAMES: i32 = 16;

/// The parts of a wooden figure: two ends, how thick, and the bone that moves it.
const PARTS: [([f32; 3], [f32; 3], f32, u8); 9] = [
    ([0.0, 0.95, 0.0], [0.0, 1.5, 0.0], 0.24, 0),
    ([0.0, 1.62, 0.0], [0.0, 2.02, 0.0], 0.09, 1),
    ([0.0, 2.02, 0.0], [0.0, 2.12, 0.0], 0.25, 1),
    ([0.2, 1.52, 0.0], [0.62, 1.52, 0.0], 0.1, 2),
    ([0.62, 1.52, 0.0], [1.08, 1.52, 0.0], 0.085, 3),
    ([-0.2, 1.52, 0.0], [-0.62, 1.52, 0.0], 0.1, 4),
    ([-0.62, 1.52, 0.0], [-1.08, 1.52, 0.0], 0.085, 5),
    ([0.14, 0.9, 0.0], [0.16, 0.12, 0.0], 0.12, 0),
    ([-0.14, 0.9, 0.0], [-0.16, 0.12, 0.0], 0.12, 0),
];
/// Where each bone turns, and the bone that carries it.
const JOINTS: [([f32; 3], usize); 6] = [
    ([0.0, 0.0, 0.0], 0),
    ([0.0, 1.6, 0.0], 0),
    ([0.2, 1.52, 0.0], 0),
    ([0.62, 1.52, 0.0], 2),
    ([-0.2, 1.52, 0.0], 0),
    ([-0.62, 1.52, 0.0], 4),
];

fn fx(v: f32) -> Fx {
    Fx((v * 65_536.0).round() as i32)
}

fn vec3([x, y, z]: [f32; 3]) -> Vec3Fx {
    Vec3Fx::new(fx(x), fx(y), fx(z))
}

/// A number from 0 to 1 that looks random, the `k`th of splat `i`.
fn grain(i: usize, k: u64) -> f32 {
    let x = (i as u64 * 8 + k + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let x = (x ^ x >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ x >> 31) >> 40) as f32 / (1u64 << 24) as f32
}

/// A splat on the skin of a part, which is a rod with round ends. Its bone is told by `opacity` alone, a little.
fn splat(i: usize, count: usize) -> PlySplat {
    let (a, b, r, bone) = PARTS[i % PARTS.len()];
    let along: [f32; 3] = [0, 1, 2].map(|k| b[k] - a[k]);
    let long = along.iter().map(|v| v * v).sum::<f32>().sqrt();
    let up = along.map(|v| v / long);
    let side = if up[1].abs() > 0.5 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let cross = |u: [f32; 3], v: [f32; 3]| {
        [1, 2, 0].map(|k: usize| u[k] * v[(k + 1) % 3] - u[(k + 1) % 3] * v[k])
    };
    let side = cross(up, side);
    let other = cross(up, side);
    // Along the rod, and over its two round ends.
    let t = grain(i, 1) * (long + 2.0 * r) - r;
    let (sin, cos) = (grain(i, 2) * std::f32::consts::TAU).sin_cos();
    let over = if t < 0.0 { t } else { (t - long).max(0.0) } / r;
    let wide = (1.0 - over * over).max(0.0).sqrt();
    let n = [0, 1, 2].map(|k| (side[k] * cos + other[k] * sin) * wide + up[k] * over);
    let at = [0, 1, 2].map(|k| a[k] + up[k] * t.clamp(0.0, long) + n[k] * r);
    // Rings in the wood, and red bands.
    let ring = 0.12 * (t * 55.0 + 2.0 * cos).sin() + 0.08 * grain(i, 3);
    let band = (t / long - 0.8).abs() < 0.07;
    let color = if band {
        [0.75, 0.16, 0.12]
    } else {
        [0.80 + ring, 0.58 + ring, 0.36 + ring * 0.7]
    };
    let w = ((1.0 + n[2].max(-0.999)) * 0.5).sqrt();
    let size = 3.0 * (r * (long + 2.0 * r) / count as f32).sqrt();
    PlySplat {
        pos: at,
        harmonic: color.map(|v| (v - 0.5) / 0.282_094_8),
        opacity: 3.0 + f32::from(bone) * 0.2,
        log_size: [size.ln(), size.ln(), size.ln() - 2.5],
        turn: [w, -n[1] / (2.0 * w), n[0] / (2.0 * w), 0.0],
    }
}

/// The figure, with directions and bones or without.
fn figure(count: usize, live: bool) -> Result<SplatCloud3dId> {
    let splats: Vec<PlySplat> = (0..count).map(|i| splat(i, count)).collect();
    let set = SplatSettings {
        up: SplatUp::Y,
        max_splats: count,
        ..SplatSettings::default()
    };
    let made = convert(&splats, &set)?;
    let bones = |s: &assets3d::Splat3d| {
        let solid = f32::from(s.color[3]) / 255.0;
        let bone = ((solid / (1.0 - solid)).ln() - 3.0) / 0.2;
        let bone = bone.round().clamp(0.0, 5.0) as u8;
        SplatBones3d {
            joints: [bone, JOINTS[usize::from(bone)].1 as u8, 0, 0],
            weights: [SPLAT_WEIGHT / 50, 0, 0],
        }
    };
    let one = |v: f32| v.to_bits();
    let still = [0, 1, 2].map(|r| [0, 1, 2, 3].map(|c| one(if r == c { 1.0 } else { 0.0 })));
    let skin = SplatSkin3d {
        from_rest: vec![still; JOINTS.len()],
        splats: made.cloud.splats.iter().map(bones).collect(),
    };
    let extras = SplatExtras3d {
        facings: facings(&made.cloud),
        skin: Some(skin),
        ..SplatExtras3d::default()
    };
    let extras = if live {
        extras
    } else {
        SplatExtras3d::default()
    };
    let blob: &'static [u8] = Vec::leak(made.cloud.encode_with(&extras)?);
    let pack = Box::leak(Box::new(SplatPack {
        blobs: Vec::leak(vec![blob]),
        bounds: Vec::leak(vec![made.bounds]),
    }));
    Ok(SplatCloud3dId { pack, index: 0 })
}

/// The bones with these turns, in degrees about x, y and z.
fn pose(turns: [[i32; 3]; 6]) -> Vec<Affine3> {
    let mut out: Vec<Affine3> = Vec::new();
    for ((at, parent), turn) in JOINTS.into_iter().zip(turns) {
        let axes = [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::Z].into_iter().zip(turn);
        let turn = axes.fold(QuatFx::IDENTITY, |q, (axis, degrees)| {
            q.mul(QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees)))
        });
        let there = Affine3::from_trs(vec3(at), turn, Vec3Fx::ONE);
        let back = Affine3::from_trs(vec3(at).neg(), QuatFx::IDENTITY, Vec3Fx::ONE);
        let own = there.then(back);
        out.push(out.get(parent).map_or(own, |p: &Affine3| p.then(own)));
    }
    out
}

fn scene(eye: [f32; 3], target: [f32; 3]) -> DrawList3d {
    let at = |v| WorldPos3::ORIGIN.offset(vec3(v));
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(32),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(60),
    };
    list.set_camera(Camera3d::look_at(
        at(eye),
        at(target),
        Vec3Fx::Y,
        projection,
    ));
    let rgb = |r, g, b| Color::Rgba(Rgba::new(r, g, b, 255));
    list.set_environment(Environment3d {
        sky: Sky3d::Gradient {
            zenith: rgb(96, 118, 160),
            horizon: rgb(150, 160, 180),
            nadir: rgb(80, 74, 70),
        },
        ambient_intensity: Fx::ratio(1, 2),
        ..Environment3d::default()
    });
    let light = |kind, color, intensity, shadows| DrawItem3d::Light {
        kind,
        color,
        intensity,
        shadows,
    };
    let direction = vec3([-0.75, -0.8, -0.55]);
    let sun = Light3dKind::Directional { direction };
    list.push(1, light(sun, rgb(255, 240, 215), Fx::ratio(7, 2), true));
    let pos = at([1.35, 1.0, 1.3]);
    let range = Fx::from_int(4);
    let lamp = Light3dKind::Point { pos, range };
    list.push(2, light(lamp, rgb(60, 120, 255), Fx::from_int(5), false));
    let mut ground = Material3d::pbr(rgb(150, 145, 140));
    ground.roughness = 255;
    let pose = Pose3d {
        pos: at([0.0, -0.1, 0.0]),
        rot: QuatFx::IDENTITY,
    };
    list.push(
        3,
        DrawItem3d::Primitive {
            pose,
            scale: vec3([40.0, 0.2, 40.0]),
            shape: Primitive3d::Box,
            material: ground,
            cast_shadows: false,
        },
    );
    list
}

fn stand(
    list: &mut DrawList3d,
    id: u32,
    (cloud, x): (SplatCloud3dId, f32),
    light: Option<SplatLight3d>,
    bones: &[Affine3],
) {
    let skin_pose = match bones {
        [] => DrawSlice3d::default(),
        bones => list.alloc_skin_pose(bones),
    };
    let item = DrawItem3d::LiveSplatCloud {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN.offset(vec3([x, 0.0, 0.0])),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        cloud,
        tint: Color::White,
        light,
        skin_pose,
        cast_shadows: true,
    };
    list.push(id, item);
}

fn ordinary(cloud: SplatCloud3dId) -> DrawItem3d {
    DrawItem3d::SplatCloud {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        cloud,
        tint: Color::White,
        cast_shadows: true,
    }
}

fn draw_picture(path: &str) -> Result<()> {
    let cloud = figure(90_000, true)?;
    let mut list = scene([0.0, 1.7, 7.4], [0.0, 1.12, 0.0]);
    let lit = Some(SplatLight3d::default());
    stand(&mut list, 10, (cloud, -2.6), None, &[]);
    stand(&mut list, 11, (cloud, 0.0), lit, &[]);
    let wave = pose([
        [0; 3],
        [0, 25, 14],
        [0, 0, 35],
        [0, 0, 75],
        [0, 20, 60],
        [0, 60, 20],
    ]);
    stand(&mut list, 12, (cloud, 2.6), lit, &wave);
    let image = Capturer::new()?.capture_3d(&list, &DrawList::default(), [1440, 640])?;
    image.write_png(std::path::Path::new(path))
}

/// The middle one of the times of some frames, in milliseconds. The first is left out.
fn time(mut frame: impl FnMut(i32) -> Result<()>) -> Result<f64> {
    let mut times = Vec::new();
    for i in 0..=FRAMES {
        let start = Instant::now();
        frame(i)?;
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    times.remove(0);
    times.sort_by(f64::total_cmp);
    Ok(times[times.len() / 2])
}

fn measure(count: usize) -> Result<()> {
    let cloud = figure(count, true)?;
    let mut cap = Capturer::new()?;
    let lit = Some(SplatLight3d::default());
    let shiny = Some(SplatLight3d {
        gloss: SplatGloss3d::Even {
            roughness: Fx::ratio(35, 100),
            metallic: Fx::ZERO,
        },
        ..SplatLight3d::default()
    });
    // The same cloud as an ordinary one, which has neither.
    let plain = figure(count, false)?;
    for (name, light, posed) in [
        ("ordinary", None, false),
        ("in its own colours", None, false),
        ("lit", lit, false),
        ("shiny", shiny, false),
        ("posed", None, true),
        ("lit and posed", lit, true),
    ] {
        let mut took = [0.0; 2];
        for (moves, took) in [false, true].into_iter().zip(&mut took) {
            *took = time(|i| {
                let i = if moves { i } else { 0 };
                let around = (i as f32 * 0.15).sin_cos();
                let mut list = scene([around.0 * 6.0, 1.5, around.1 * 6.0], [0.0, 1.2, 0.0]);
                let bones = pose([
                    [0; 3],
                    [0, i, 0],
                    [0, 0, i],
                    [0, i, 0],
                    [0, 0, -i],
                    [0, i, 0],
                ]);
                let bones = if posed { &bones[..] } else { &[] };
                if name == "ordinary" {
                    list.push(10, ordinary(plain));
                } else {
                    stand(&mut list, 10, (cloud, 0.0), light, bones);
                }
                cap.capture_3d(&list, &DrawList::default(), [640, 360])?;
                Ok(())
            })?;
        }
        println!(
            "{count:>8} | {name:<18} | {:>8.1} | {:>8.1}",
            took[0], took[1]
        );
    }
    let blob = cloud.pack.blobs[0];
    let asset = SplatCloudAsset3d::decode(blob)?;
    let skin = SplatSkin3d::decode(blob, asset.splats.len())?.context("bones")?;
    let (rest, mut places) = (SplatPlaces::new(&asset), SplatPlaces::default());
    let rows = from_capture(&skin, &vec![[[1.0, 0.0, 0.0, 0.0]; 3]; JOINTS.len()]);
    let posing = time(|_| {
        rest.posed(&skin, &rows, assets3d::SPLATS_IN_BLOCK, &mut places);
        Ok(())
    })?;
    let packing = time(|_| {
        let all: Vec<SplatFacing3d> = facings(&asset);
        std::hint::black_box(all);
        Ok(())
    })?;
    println!("{count:>8} | posing alone {posing:.2}, directions in the packer {packing:.0}");
    Ok(())
}

fn main() -> Result<()> {
    if let Some(path) = std::env::args().nth(1) {
        return draw_picture(&path);
    }
    println!("milliseconds a frame of 640 by 360, the middle one of {FRAMES}");
    println!(
        "{:>8} | {:<18} | {:>8} | {:>8}",
        "splats", "cloud", "still", "moving"
    );
    [20_000, 200_000].into_iter().try_for_each(measure)
}

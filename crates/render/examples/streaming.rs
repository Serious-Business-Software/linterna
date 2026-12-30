//! Measures what a huge ground costs when it is loaded piece by piece, without a window.
//!
//! It needs `--features d3` and does not compile without it.
//!
//! `cargo run --release -p render --features d3 --example streaming` prints the numbers. With a path for a PNG behind it, it
//! draws a picture instead: the ground in the first frame on the left and when all is loaded on the right, as a game
//! shows it and with how much detail each place has.

use anyhow::Result;
use assets3d::{
    AuthoredForward, L3dVertexWords, L3dView, ModelAsset3d, ModelSimData, SubmeshAsset3d,
};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2, cook_streamed_model};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Light3dKind, Mesh3dId, ModelPack, Pose3d, Projection3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::CapturePass3d;
use std::time::Instant;

const SIZE: [u32; 2] = [1280, 720];
const HALF: [u32; 2] = [640, 400];

fn height(x: f32, z: f32) -> f32 {
    let hills = (x * 0.043).sin() * (z * 0.037).cos() * 7.0 + (x * 0.017 + z * 0.023).sin() * 9.0;
    let rocks = (x * 0.31).sin() * (z * 0.27).sin() * 0.9 + (x * 0.9 + z * 0.4).sin() * 0.25;
    hills + rocks + (x * 2.3).sin() * (z * 2.9).cos() * 0.06
}

/// A hilly ground of `n` by `n` squares, 400 units wide.
fn ground(n: u32) -> ModelAsset3d {
    let at = |v: u32| v as f32 / n as f32 * 400.0 - 200.0;
    let vertex = |i: u32| {
        let (x, z) = (at(i % (n + 1)), at(i / (n + 1)));
        let y = height(x, z);
        let slope = [height(x + 0.2, z), height(x, z + 0.2)].map(|h| (h - y) / 0.2);
        let long = (slope[0] * slope[0] + slope[1] * slope[1] + 1.0).sqrt();
        let steep = (slope[0].hypot(slope[1])).min(1.0);
        let color = [
            90.0 + 70.0 * steep,
            130.0 - 30.0 * steep,
            60.0 + 40.0 * steep,
            255.0,
        ];
        L3dVertexWords {
            pos: [x, y, z].map(f32::to_bits),
            normal: [-slope[0], 1.0, -slope[1]].map(|v| (v / long).to_bits()),
            uv0: [0; 2],
            tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
            color_rgba8: u32::from_le_bytes(color.map(|v| v as u8)),
            uv1: [0; 2],
            joints_u8x4: 0,
            weights_unorm16x4: [0; 2],
        }
    };
    let square = |c: u32| {
        let a = c / n * (n + 1) + c % n;
        [a, a + n + 1, a + n + 2, a, a + n + 2, a + 1]
    };
    ModelAsset3d {
        fingerprint: [1; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(200))),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "ground".into(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: Vec::new(),
            vertices: (0..(n + 1) * (n + 1)).map(vertex).collect(),
            indices: (0..n * n).flat_map(square).collect(),
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    }
}

fn id(bytes: Vec<u8>) -> Mesh3dId {
    let blobs = Vec::leak(vec![&*Vec::leak(bytes)]);
    let pack = Box::leak(Box::new(ModelPack { blobs }));
    Mesh3dId { pack, index: 0 }
}

fn at(place: [f32; 3]) -> WorldPos3 {
    let [x, y, z] = place.map(|v| Fx((v * 65536.0) as i32));
    WorldPos3::from_units(x, y, z)
}

fn scene(mesh: Mesh3dId, eye: [f32; 3], to: [f32; 3]) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(1000),
    };
    list.set_camera(Camera3d::look_at(at(eye), at(to), Vec3Fx::Y, projection));
    let kind = Light3dKind::Directional {
        direction: Vec3Fx::new(Fx::ratio(2, 3), Fx::from_int(-1), Fx::ratio(-1, 3)),
    };
    let sun = DrawItem3d::Light {
        kind,
        color: Color::White,
        intensity: Fx::from_int(2),
        shadows: false,
    };
    list.push(1, sun);
    let ground = DrawItem3d::Mesh {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        mesh,
        submesh: None,
        material_override: None,
        cast_shadows: true,
    };
    list.push(2, ground);
    list
}

/// Frame `f` of a run over the ground at 12 units a second.
fn run(mesh: Mesh3dId, f: u32) -> DrawList3d {
    let turn = f as f32 / 60.0 * 12.0 / 100.0;
    let place = |turn: f32, up: f32| {
        let (x, z) = (turn.sin() * 100.0, turn.cos() * 100.0);
        [x, height(x, z) + up, z]
    };
    scene(mesh, place(turn, 1.8), place(turn + 0.2, 1.0))
}

fn table() -> Result<()> {
    let mib = |n: u64| n as f64 / 1_048_576.0;
    let model = ground(1440);
    let options = ModelPackOptions::default();
    println!("{} triangles", model.submeshes[0].indices.len() / 3);
    for streamed in [false, true] {
        let start = Instant::now();
        let bytes = match streamed {
            true => cook_streamed_model(&model, &options)?.0,
            false => cook_model_to_l3d2(&model, &options)?,
        };
        let packed = start.elapsed().as_secs_f64();
        let view = L3dView::parse(&bytes)?;
        let raw = |tag| u64::from(view.chunk_entry(tag).map_or(0, |e| e.raw_len));
        let clusters = view.clusters(&view.meta()?)?;
        let simpler: usize = clusters.iter().map(|c| c.1.simpler.len() * 4).sum();
        println!(
            "\nstreamed: {streamed}. Packed in {packed:.1} s, file {:.1} MiB, always on the graphics card {:.1} MiB",
            mib(bytes.len() as u64),
            mib(raw(*b"VERT") + raw(*b"INDX") + simpler as u64),
        );
        let mesh = id(bytes);
        for memory in if streamed { &[64, 16][..] } else { &[64] } {
            let mut capturer = Capturer::new()?;
            capturer.composer().d3_mut().stream_at_once(false);
            let (mut times, mut behind, mut late) = (Vec::new(), 0, 0);
            let (mut wanted, mut chosen, mut bytes) = (0, 0, 0);
            for f in 0..600 {
                let mut list = run(mesh, f);
                list.set_streaming_memory(*memory);
                let start = Instant::now();
                capturer.capture_3d(&list, &DrawList::default(), SIZE)?;
                times.push(start.elapsed().as_secs_f64() * 1e3);
                let now = capturer.composer().d3().streaming();
                wanted = wanted.max(now.wanted);
                chosen = chosen.max(now.chosen);
                bytes = bytes.max(now.bytes);
                late += u32::from(now.ready < now.chosen);
                if now.ready < now.chosen && late == f + 1 {
                    behind = f + 1;
                }
            }
            let first = times.remove(0);
            times.sort_by(f64::total_cmp);
            println!(
                "  {memory} MiB: first frame {first:.0} ms, then {:.2} ms in the middle and {:.2} ms at most, with reading the picture back. Pages: {wanted} needed and {chosen} chosen at most, {:.1} MiB. All there after {behind} frames, {late} of 600 frames without some",
                times[times.len() / 2],
                times[times.len() - 1],
                mib(bytes),
            );
        }
    }
    Ok(())
}

fn picture(path: &str) -> Result<()> {
    let mesh = id(cook_streamed_model(&ground(720), &ModelPackOptions::default())?.0);
    let list = scene(mesh, [-60.0, 38.0, 190.0], [20.0, -30.0, 0.0]);
    let [w, h] = HALF.map(|v| v as usize);
    let mut pixels = vec![0; w * h * 16];
    for (row, pass) in [CapturePass3d::Color, CapturePass3d::DetailLevels]
        .into_iter()
        .enumerate()
    {
        for (column, whole) in [false, true].into_iter().enumerate() {
            let mut capturer = Capturer::new()?;
            capturer.composer().d3_mut().stream_at_once(whole);
            let drawn = capturer.capture_pass_3d(&list, &DrawList::default(), HALF, pass)?;
            for (y, line) in drawn.pixels.chunks_exact(w * 4).enumerate() {
                let to = ((row * h + y) * 2 + column) * w * 4;
                pixels[to..to + w * 4].copy_from_slice(line);
            }
        }
    }
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(file, HALF[0] * 2, HALF[1] * 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}

fn main() -> Result<()> {
    match std::env::args().nth(1) {
        Some(path) => picture(&path),
        None => table(),
    }
}

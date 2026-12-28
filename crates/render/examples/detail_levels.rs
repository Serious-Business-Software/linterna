//! Measures what large models and many models cost to draw, without a window.
//!
//! It needs `--features d3` and does not compile without it.
//!
//! `cargo run --release -p render --features d3 --example detail_levels` prints a table.
//!
//! "before" draws everything that a camera was given, with three versions of each whole part. "after" leaves out what is
//! out of view and cuts large parts into clusters.

use anyhow::Result;
use assets3d::{
    AuthoredForward, L3dVertexWords, L3dView, ModelAsset3d, ModelSimData, SubmeshAsset3d,
};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Light3dKind, Mesh3dId, ModelPack, Pose3d, Projection3d,
};
use game::render::{Quality, RenderPlan};
use game::{Color, DrawList, View};
use render::compose::{Composer, GameFrame};
use render::d3::ViewStats3d;
use render::gpu::Gpu;
use std::time::Instant;

const SIZE: [u32; 2] = [1280, 720];
const FRAMES: i32 = 16;

struct Mesh {
    vertices: Vec<L3dVertexWords>,
    indices: Vec<u32>,
}

fn corner(pos: [f32; 3], normal: [f32; 3], color: [u8; 3]) -> L3dVertexWords {
    let long = normal.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    L3dVertexWords {
        pos: pos.map(f32::to_bits),
        normal: normal.map(|v| (v / long).to_bits()),
        uv0: [0; 2],
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: u32::from_le_bytes([color[0], color[1], color[2], 255]),
        uv1: [0; 2],
        joints_u8x4: 0,
        weights_unorm16x4: [0; 2],
    }
}

fn height(x: f32, z: f32) -> f32 {
    let hills = (x * 0.043).sin() * (z * 0.037).cos() * 7.0 + (x * 0.017 + z * 0.023).sin() * 9.0;
    let rocks = (x * 0.31).sin() * (z * 0.27).sin() * 0.9 + (x * 0.9 + z * 0.4).sin() * 0.25;
    hills + rocks + (x * 2.3).sin() * (z * 2.9).cos() * 0.06
}

/// A hilly ground of `n` by `n` squares, 400 units wide.
fn ground(n: u32) -> Mesh {
    let at = |v: u32| v as f32 / n as f32 * 400.0 - 200.0;
    let vertex = |i: u32| {
        let (x, z) = (at(i % (n + 1)), at(i / (n + 1)));
        let y = height(x, z);
        let slope = [height(x + 0.2, z), height(x, z + 0.2)].map(|h| (h - y) / 0.2);
        let steep = (slope[0].hypot(slope[1])).min(1.0);
        let color = [
            90.0 + 70.0 * steep,
            130.0 - 30.0 * steep,
            60.0 + 40.0 * steep,
        ];
        corner(
            [x, y, z],
            [-slope[0], 1.0, -slope[1]],
            color.map(|v| v as u8),
        )
    };
    let square = |c: u32| {
        let a = c / n * (n + 1) + c % n;
        [a, a + n + 1, a + n + 2, a, a + n + 2, a + 1]
    };
    Mesh {
        vertices: (0..(n + 1) * (n + 1)).map(vertex).collect(),
        indices: (0..n * n).flat_map(square).collect(),
    }
}

/// A rough ball of radius 1, with `n` rings of `2 * n` squares.
fn boulder(n: u32) -> Mesh {
    let around = 2 * n;
    let vertex = |i: u32| {
        let (sin_up, cos_up) =
            ((i / (around + 1)) as f32 / n as f32 * std::f32::consts::PI).sin_cos();
        let (sin, cos) =
            ((i % (around + 1)) as f32 / around as f32 * std::f32::consts::TAU).sin_cos();
        let d = [sin_up * cos, cos_up, sin_up * sin];
        let r = 1.0 + 0.06 * (d[0] * 7.0).sin() * (d[1] * 9.0).cos() + 0.01 * (d[2] * 41.0).sin();
        corner(d.map(|v| v * r), d, [150, 140, 130])
    };
    let square = |c: u32| {
        let a = c / around * (around + 1) + c % around;
        [a, a + 1, a + around + 2, a, a + around + 2, a + around + 1]
    };
    Mesh {
        vertices: (0..(n + 1) * (around + 1)).map(vertex).collect(),
        indices: (0..n * around).flat_map(square).collect(),
    }
}

/// Packs a mesh, and says how long that took.
fn pack(mesh: Mesh, lod_ratios: Option<Vec<f32>>) -> Result<(Vec<u8>, f64)> {
    let model = ModelAsset3d {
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
            name: "mesh".into(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: Vec::new(),
            vertices: mesh.vertices,
            indices: mesh.indices,
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    };
    let options = ModelPackOptions {
        lod_ratios,
        ..ModelPackOptions::default()
    };
    let start = Instant::now();
    let bytes = cook_model_to_l3d2(&model, &options)?;
    Ok((bytes, start.elapsed().as_secs_f64()))
}

fn id(bytes: Vec<u8>) -> Mesh3dId {
    let blobs = Vec::leak(vec![&*Vec::leak(bytes)]);
    let pack = Box::leak(Box::new(ModelPack { blobs }));
    Mesh3dId { pack, index: 0 }
}

fn fx(v: f32) -> Fx {
    Fx((v * 65536.0) as i32)
}

fn at([x, y, z]: [f32; 3]) -> WorldPos3 {
    WorldPos3::from_units(fx(x), fx(y), fx(z))
}

fn scene(eye: [f32; 3], to: [f32; 3], shadows: bool) -> DrawList3d {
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
    let light = DrawItem3d::Light {
        kind,
        color: Color::White,
        intensity: Fx::from_int(2),
        shadows,
    };
    list.push(1, light);
    list
}

fn place(list: &mut DrawList3d, mesh: Mesh3dId, pos: [f32; 3], scale: f32) {
    let item = DrawItem3d::Mesh {
        pose: Pose3d {
            pos: at(pos),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::splat(fx(scale)),
        mesh,
        submesh: None,
        material_override: None,
        cast_shadows: true,
    };
    list.push(2, item);
}

/// The middle values over the frames of a scene.
struct Cost {
    stats: ViewStats3d,
    /// Milliseconds to list and submit a frame, until the picture is done, and for the graphics card alone.
    cpu: f64,
    frame: f64,
    gpu: Option<f64>,
}

fn middle(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or_default()
}

fn measure(gpu: &Gpu, unseen: bool, scene: &dyn Fn(i32) -> DrawList3d) -> Cost {
    let mut composer = Composer::new(
        gpu,
        render::pipeline::OFFSCREEN_FORMAT,
        &[],
        Some(Quality::Full),
    );
    composer.d3_mut().draw_unseen(unseen);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("measured"),
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: render::pipeline::OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let plan = RenderPlan::default();
    let flat = DrawList::default();
    let (mut cpu, mut whole, mut stats, mut times) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // The first two frames upload and make pipelines.
    for i in -2..FRAMES {
        if i == 0 {
            composer.time_frames(gpu);
            (cpu, whole, stats) = Default::default();
        }
        let list = scene(i.max(0));
        let look = View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        };
        let start = Instant::now();
        let frame = GameFrame::still_3d(&flat, &list, &plan, look, None, 255, 0, 60);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        composer.draw(gpu, &mut encoder, &view, SIZE, &frame);
        gpu.queue.submit([encoder.finish()]);
        cpu.push(start.elapsed().as_secs_f64() * 1e3);
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        whole.push(start.elapsed().as_secs_f64() * 1e3);
        stats.push(composer.d3().view_stats());
        composer.take_gpu_times(gpu, &mut times);
    }
    stats.sort_by_key(|s| s.triangles + s.shadow_triangles);
    Cost {
        stats: stats[stats.len() / 2],
        cpu: middle(cpu),
        frame: middle(whole),
        gpu: (!times.is_empty()).then(|| middle(times.iter().map(|&t| t as f64 / 1e6).collect())),
    }
}

fn row(name: &str, cost: &Cost) {
    let s = &cost.stats;
    let gpu = cost.gpu.map_or("-".to_owned(), |t| format!("{t:.2}"));
    println!(
        "| {name} | {} | {} | {} | {} | {} | {} | {:.2} | {gpu} | {:.2} |",
        s.parts,
        s.hidden,
        s.draws,
        s.triangles,
        s.shadow_draws,
        s.shadow_triangles,
        cost.cpu,
        cost.frame
    );
}

fn table() -> Result<()> {
    let gpu = Gpu::new_headless_timed()?;
    println!("{}\n", gpu.adapter_summary());
    let whole = || Some(vec![1.0, 0.5, 0.25]);
    let mut meshes = Vec::new();
    for (name, make) in [
        ("ground", &(|| ground(720)) as &dyn Fn() -> Mesh),
        ("boulder of a million", &|| boulder(720)),
        ("small boulder", &|| boulder(50)),
    ] {
        let mesh = make();
        let (triangles, vertices) = (mesh.indices.len() / 3, mesh.vertices.len());
        println!("{name}: {triangles} triangles, {vertices} vertices");
        let mut both = Vec::new();
        for (kind, ratios) in [("before", whole()), ("after", None)] {
            let (bytes, seconds) = pack(make(), ratios)?;
            let view = L3dView::parse(&bytes)?;
            let raw = |tag| view.chunk_entry(tag).map_or(0, |e| e.raw_len);
            let clusters = view.clusters(&view.meta()?)?;
            let simpler: usize = clusters.iter().map(|c| c.1.simpler.len() * 4).sum();
            let mib = |n: usize| n as f64 / 1_048_576.0;
            println!(
                "  {kind}: packed in {seconds:.2} s, file {:.1} MiB, on the graphics card {:.1} MiB of vertices and {:.1} MiB of indices",
                mib(bytes.len()),
                mib(raw(*b"VERT") as usize),
                mib(raw(*b"INDX") as usize + simpler),
            );
            both.push(id(bytes));
        }
        meshes.push([both[0], both[1]]);
    }
    println!(
        "\n| scene | parts | out of view | draws | triangles | shadow draws | shadow triangles | processor ms | graphics ms | whole frame ms |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|");
    let versions = [("before", 0, true), ("after", 1, false)];
    for (kind, v, unseen) in versions {
        let [ground, big, small] = [meshes[0][v], meshes[1][v], meshes[2][v]];
        for (name, up, shadows) in [
            ("ground, on foot", 1.8, false),
            ("ground, from the air", 60.0, false),
        ] {
            let cost = measure(&gpu, unseen, &|f| {
                let (sin, cos) = (f as f32 * 0.4).sin_cos();
                let (x, z) = (sin * 60.0, cos * 60.0);
                let eye = [x, height(x, z) + up, z];
                let mut list = scene(
                    eye,
                    [x + cos * 40.0, eye[1] - up * 0.4, z - sin * 40.0],
                    shadows,
                );
                place(&mut list, ground, [0.0; 3], 1.0);
                list
            });
            row(&format!("{name}, {kind}"), &cost);
        }
        for (name, away) in [("close", 1.3), ("whole in view", 2.6), ("far", 40.0)] {
            let cost = measure(&gpu, unseen, &|f| {
                let (sin, cos) = (f as f32 * 0.4).sin_cos();
                let mut list = scene([sin * away, 0.0, cos * away], [0.0; 3], false);
                place(&mut list, big, [0.0; 3], 1.0);
                list
            });
            row(&format!("boulder of a million, {name}, {kind}"), &cost);
        }
        for (name, spread, shadows) in [
            ("2,000 boulders all around", 4.0, false),
            ("2,000 boulders all around, shadows", 4.0, true),
            ("2,000 boulders all in view", 0.0, false),
        ] {
            let cost = measure(&gpu, unseen, &|f| {
                let (sin, cos) = (f as f32 * 0.4).sin_cos();
                let mut list = scene([0.0, 2.0, 0.0], [sin * 10.0, 1.0, cos * 10.0], shadows);
                for i in 0..2000 {
                    let (x, y) = (i % 50 - 25, i / 50 - 20);
                    let pos = if spread > 0.0 {
                        [x as f32 * spread + 2.0, 0.0, y as f32 * spread + 2.0]
                    } else {
                        let (x, y) = (x as f32 * 1.5, y as f32 * 1.2);
                        [sin * 60.0 + cos * x, 2.0 + y, cos * 60.0 - sin * x]
                    };
                    place(&mut list, small, pos, 0.5);
                }
                list
            });
            row(&format!("{name}, {kind}"), &cost);
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    table()
}

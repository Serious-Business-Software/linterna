//! Measures what large models cost to pack.
//!
//! It needs `--features d3` and does not compile without it.
//!
//! `cargo run --release -p render --features d3 --example detail_levels` prints the numbers. "before" packs three
//! versions of the whole mesh, "after" cuts it into clusters.

use anyhow::Result;
use assets3d::{
    AuthoredForward, L3dVertexWords, L3dView, ModelAsset3d, ModelSimData, SubmeshAsset3d,
};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use fixed::{Aabb3, Fx, Vec3Fx};
use std::time::Instant;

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

fn table() -> Result<()> {
    let whole = || Some(vec![1.0, 0.5, 0.25]);
    for (name, make) in [
        ("ground", &(|| ground(720)) as &dyn Fn() -> Mesh),
        ("boulder of a million", &|| boulder(720)),
        ("small boulder", &|| boulder(50)),
    ] {
        let mesh = make();
        let (triangles, vertices) = (mesh.indices.len() / 3, mesh.vertices.len());
        println!("{name}: {triangles} triangles, {vertices} vertices");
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
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    table()
}

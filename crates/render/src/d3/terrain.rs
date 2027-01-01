//! Cached TileExtrusion and HeightField 3D terrain mesh builder and GPU cache.

use crate::gpu::Gpu;
use bytemuck::cast_slice as bytes;
use game::Color;
use game::d3::{DrawItem3d, HeightFieldSpec, Material3d, TileExtrusionSpec};
use render_core::mesh3d_gen::Vertex3d;
use render_core::view3d::Box3;
use std::collections::HashMap;
use wgpu::{BufferUsages as Bu, util::BufferInitDescriptor as Bid, util::DeviceExt};

pub type TerrainJob = (u32, (u32, u64), u32, u32, bool);
pub type Part3d = (Material3d, u32, u32);
type Wb = wgpu::Buffer;

#[derive(Default)]
pub struct TerrainMesh3d {
    pub vertices: Vec<Vertex3d>,
    pub indices: Vec<u32>,
    pub parts: Vec<Part3d>,
    pub bounds: [f32; 4],
}

pub struct CachedTerrain3d(
    pub Wb,
    pub Wb,
    pub Vec<Part3d>,
    pub [f32; 4],
    u8,
    pub Vec<Box3>,
    /// Which upload made it, counted from 1. Another ground can have the same id and revision once this one is forgotten.
    pub u64,
);

#[derive(Default)]
pub struct TerrainCache3d {
    pub entries: HashMap<(u32, u64), CachedTerrain3d>,
    pub uploads: u64,
}

impl TerrainCache3d {
    pub fn finish_frame(&mut self) {
        self.entries.retain(|_, e| {
            e.4 = e.4.saturating_add(1);
            e.4 <= 2
        });
    }
    pub fn ensure_item(&mut self, gpu: &Gpu, id: u32, it: &DrawItem3d) -> Option<(u32, u64)> {
        let rev = match it {
            DrawItem3d::TileExtrusion { spec, .. } => spec.revision,
            DrawItem3d::HeightField { spec, .. } => spec.revision,
            _ => return None,
        };
        let key = (id, rev);
        if !self.entries.contains_key(&key) {
            let m = match it {
                DrawItem3d::TileExtrusion { spec, .. } => build_tile_extrusion_mesh(spec),
                DrawItem3d::HeightField { spec, .. } => build_height_field_mesh(spec),
                _ => return None,
            };
            let mk = |c, u| {
                gpu.device.create_buffer_init(&Bid {
                    label: None,
                    contents: c,
                    usage: u,
                })
            };
            let around = m.parts.iter().map(|&(_, first, count)| {
                let of_part = &m.indices[first as usize..(first + count) as usize];
                let places = of_part.iter().map(|&i| m.vertices[i as usize].pos);
                Box3::around(places).unwrap_or(Box3::EVERYWHERE)
            });
            let around = around.collect();
            let vb = mk(bytes(&m.vertices), Bu::VERTEX);
            let ib = mk(bytes(&m.indices), Bu::INDEX);
            self.uploads += 1;
            self.entries.insert(
                key,
                CachedTerrain3d(vb, ib, m.parts, m.bounds, 0, around, self.uploads),
            );
        }
        self.entries.get_mut(&key).expect("just ensured").4 = 0;
        Some(key)
    }
}

fn v3(pos: [f32; 3], normal: [f32; 3], uv: [f32; 2], tangent: [f32; 4]) -> Vertex3d {
    Vertex3d {
        pos,
        normal,
        uv,
        tangent,
    }
}

fn fin(v: Vec<Vertex3d>, i: Vec<u32>, p: Vec<Part3d>, [w, y, h, d]: [f32; 4]) -> TerrainMesh3d {
    let bounds = [w * 0.5, y, d * 0.5, 0.5 * w.hypot(h).hypot(d) + 1.0];
    TerrainMesh3d {
        vertices: v,
        indices: i,
        parts: p,
        bounds,
    }
}

fn quad(vs: &mut Vec<Vertex3d>, b: &mut Vec<u32>, [a, e1, e2, n]: [[f32; 3]; 4]) {
    let base = vs.len() as u32;
    let t = [[n[2], 0.0, -n[0], 1.0], [1.0, 0.0, 0.0, 1.0]][usize::from(n[1] > 0.5)];
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let p = [0, 1, 2].map(|k| a[k] + e1[k] * u + e2[k] * v);
        vs.push(v3(p, n, [v, u], t));
    }
    b.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

pub fn build_tile_extrusion_mesh(spec: &TileExtrusionSpec) -> TerrainMesh3d {
    let (cols, rows) = (usize::from(spec.cols), usize::from(spec.rows));
    let fx = |v: game::Fx| v.0 as f32 / 65536.0;
    let (cs, sh) = (fx(spec.cell_size), fx(spec.step_height));
    let def = [Material3d::pbr(Color::White)];
    let mats = [&spec.materials[..], &def[..]][usize::from(spec.materials.is_empty())];
    let (mut vs, mut buckets, mut max_h) = (Vec::new(), vec![Vec::new(); mats.len()], 0u16);
    let h_at = |cx: usize, cz: usize| spec.heights.get(cz * cols + cx).copied().unwrap_or(0);
    for cz in 0..rows {
        for cx in 0..cols {
            let h = h_at(cx, cz);
            if h > 0 {
                max_h = max_h.max(h);
                let ci = cz * cols + cx;
                let mi = usize::from(*spec.cell_materials.get(ci).unwrap_or(&0));
                let bk = &mut buckets[mi.min(mats.len() - 1)];
                let (x0, z0, yt) = (cx as f32 * cs, cz as f32 * cs, f32::from(h) * sh);
                let (e1, e2, up) = ([0.0, 0.0, cs], [cs, 0.0, 0.0], [0.0, 1.0, 0.0]);
                quad(&mut vs, bk, [[x0, yt, z0], e1, e2, up]);
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx.checked_add_signed(dx).filter(|&v| v < cols);
                    let nz = cz.checked_add_signed(dz).filter(|&v| v < rows);
                    let nh = nx.zip(nz).map_or(0, |(ix, iz)| h_at(ix, iz));
                    if nh < h {
                        let (yb, fx, fz) = (f32::from(nh) * sh, dx as f32, dz as f32);
                        let (p0, p1) = (f32::from(dx > 0 || dz < 0), f32::from(dx > 0 || dz > 0));
                        let (a, w) = ([x0 + cs * p0, yb, z0 + cs * p1], [fz * cs, 0.0, -fx * cs]);
                        quad(&mut vs, bk, [a, w, [0.0, yt - yb, 0.0], [fx, 0.0, fz]]);
                    }
                }
            }
        }
    }
    let (mut indices, mut parts) = (Vec::new(), Vec::new());
    for (&mat, b) in mats.iter().zip(buckets) {
        if !b.is_empty() {
            parts.push((mat, indices.len() as u32, b.len() as u32));
            indices.extend_from_slice(&b);
        }
    }
    let mh = f32::from(max_h) * sh;
    let dims = [cols as f32 * cs, mh * 0.5, mh, rows as f32 * cs];
    fin(vs, indices, parts, dims)
}

pub fn build_height_field_mesh(spec: &HeightFieldSpec) -> TerrainMesh3d {
    let (cols, rows) = (usize::from(spec.cols), usize::from(spec.rows));
    if cols < 2 || rows < 2 || spec.heights.len() < cols * rows {
        return TerrainMesh3d::default();
    }
    let cs = spec.cell_size.0 as f32 / 65536.0;
    let h = |x: usize, z: usize| spec.heights[z * cols + x].0 as f32 / 65536.0;
    let mut vs = Vec::with_capacity(cols * rows);
    let (mut indices, mut lo, mut hi) = (Vec::new(), f32::MAX, f32::MIN);
    let span = |i, n| if i == 0 || i + 1 == n { cs } else { 2.0 * cs };
    for iz in 0..rows {
        for ix in 0..cols {
            let y = h(ix, iz);
            (lo, hi) = (lo.min(y), hi.max(y));
            let (hl, hr) = (h(ix.saturating_sub(1), iz), h((ix + 1).min(cols - 1), iz));
            let (hd, hu) = (h(ix, iz.saturating_sub(1)), h(ix, (iz + 1).min(rows - 1)));
            let (dx, dz, hx, hz) = (span(ix, cols), span(iz, rows), hr - hl, hu - hd);
            let (nx, ny, nz, tl) = (-dz * hx, dx * dz, -dx * hz, dx.hypot(hx).max(1e-6));
            let nl = nx.hypot(ny).hypot(nz).max(1e-6);
            let p = [ix as f32 * cs, y, iz as f32 * cs];
            let n = [nx / nl, ny / nl, nz / nl];
            let uv = [ix as f32 / (cols - 1) as f32, iz as f32 / (rows - 1) as f32];
            vs.push(v3(p, n, uv, [dx / tl, hx / tl, 0.0, 1.0]));
        }
    }
    for cz in 0..(rows - 1) {
        for cx in 0..(cols - 1) {
            let (i00, i01) = ((cz * cols + cx) as u32, ((cz + 1) * cols + cx) as u32);
            indices.extend_from_slice(&[i00, i01, i01 + 1, i00, i01 + 1, i00 + 1]);
        }
    }
    let (w, d) = ((cols - 1) as f32 * cs, (rows - 1) as f32 * cs);
    let parts = vec![(spec.material, 0, indices.len() as u32)];
    fin(vs, indices, parts, [w, (lo + hi) * 0.5, hi - lo, d])
}

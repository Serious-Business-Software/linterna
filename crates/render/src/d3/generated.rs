//! Meshes that games make while they run. Each is uploaded as a model with one part, and the pipelines of the packed
//! models draw it, so light, shadows, fog and order are the same for both.

use super::generated_corners::corners;
use super::models::{CachedModel3d, CachedSubmesh3d, MeshJob, ModelKey, gpu_buf, mesh_uniform};
use super::pipelines::{DrawUniform3d, Renderer3d};
use super::{BlendDraw, model_and_normal};
use crate::gpu::Gpu;
use assets3d::l3d2_meta::LodRange3d;
use assets3d::l3d2_types::VertexFormatId;
use fixed::{Fx, StateHash};
use game::d3::{DrawItem3d, DrawList3d, GeneratedMesh3d, MeshData3d};
use render_core::frame3d::Frame3d;
use std::collections::HashMap;
use wgpu::{BufferUsages, IndexFormat};

/// What a mesh was made from, and which of the meshes with the same number it is.
pub(super) type GeneratedKey = ([u32; 2], u32);

/// How many frames in a row a mesh can be missing from before its memory is released.
const KEPT_FRAMES: u8 = 2;

struct Entry {
    mesh: GeneratedMesh3d,
    model: CachedModel3d,
    bytes: u64,
    /// Frames since it was last drawn.
    unused: u8,
}

/// The generated meshes that the renderer holds now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeneratedStats3d {
    pub meshes: usize,
    /// Graphics memory for their vertices and indices.
    pub bytes: u64,
    /// How many meshes were uploaded since the start.
    pub uploads: u64,
}

#[derive(Default)]
pub(super) struct GeneratedCache3d {
    entries: HashMap<GeneratedKey, Entry>,
    uploads: u64,
}

impl GeneratedCache3d {
    pub fn get(&self, key: GeneratedKey) -> Option<&CachedModel3d> {
        self.entries.get(&key).map(|e| &e.model)
    }

    /// Uploads a mesh unless one with the same numbers is there. Nothing is ever dropped here, however many there are.
    pub fn ensure(&mut self, gpu: &Gpu, mesh: &GeneratedMesh3d) -> GeneratedKey {
        let StateHash { a, b } = mesh.id();
        let mut key = ([a, b], 0);
        while let Some(entry) = self.entries.get_mut(&key) {
            if entry.mesh == *mesh {
                // The game may have made an equal mesh again. Its own copy is quicker to know in the next frame.
                entry.mesh.clone_from(mesh);
                entry.unused = 0;
                return key;
            }
            key.1 += 1;
        }
        let (model, bytes) = upload(gpu, mesh.data());
        self.uploads += 1;
        let entry = Entry {
            mesh: mesh.clone(),
            model,
            bytes,
            unused: 0,
        };
        self.entries.insert(key, entry);
        key
    }

    pub fn finish_frame(&mut self) {
        self.entries.retain(|_, e| {
            e.unused += 1;
            e.unused <= KEPT_FRAMES
        });
    }
}

/// The mesh as a model with one part and no material, and how many bytes it takes.
fn upload(gpu: &Gpu, data: &MeshData3d) -> (CachedModel3d, u64) {
    let vertices = corners(data);
    let buffer = |bytes: &[u8], usage| gpu_buf(&gpu.device, bytes, usage);
    // The number 65,535 as a 16-bit index starts a new strip in WebGL2, which cannot be turned off there.
    let (index_buffer, index_format) = if data.positions.len() <= usize::from(u16::MAX) {
        let short: Vec<u16> = data.indices.iter().map(|&i| i as u16).collect();
        let bytes = bytemuck::cast_slice(&short);
        (buffer(bytes, BufferUsages::INDEX), IndexFormat::Uint16)
    } else {
        let bytes = bytemuck::cast_slice(&data.indices);
        (buffer(bytes, BufferUsages::INDEX), IndexFormat::Uint32)
    };
    let index_count = data.indices.len() as u32;
    let part = CachedSubmesh3d {
        vertex_buffer: buffer(bytemuck::cast_slice(&vertices), BufferUsages::VERTEX),
        index_buffer,
        index_format,
        edge_buffer: None,
        vertex_count: data.positions.len() as u32,
        index_count,
        lods: vec![LodRange3d {
            index_offset: 0,
            index_count,
            max_screen_error_px: 0,
            min_distance_fx: Fx::ZERO,
        }],
        center: [0.0; 3],
        edge_count: 0,
        vertex_format: VertexFormatId::Static32,
        material: None,
        group: 0,
        bone_palette: Vec::new(),
        morph_base: None,
        morph_targets: Vec::new(),
    };
    let bytes = part.vertex_buffer.size() + part.index_buffer.size();
    let model = CachedModel3d {
        submeshes: vec![part],
        materials: Vec::new(),
    };
    (model, bytes)
}

impl Renderer3d {
    pub fn generated_stats(&self) -> GeneratedStats3d {
        GeneratedStats3d {
            meshes: self.generated.entries.len(),
            bytes: self.generated.entries.values().map(|e| e.bytes).sum(),
            uploads: self.generated.uploads,
        }
    }

    /// Uploads the generated meshes of a camera's picture and lists their draws.
    pub(super) fn pack_generated(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &Frame3d,
        (draws, blend_draws, jobs): (
            &mut Vec<DrawUniform3d>,
            &mut Vec<(f32, BlendDraw)>,
            &mut Vec<MeshJob>,
        ),
    ) {
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            let DrawItem3d::GeneratedMesh { mesh, .. } = &list.items()[inst.item_index as usize].2
            else {
                continue;
            };
            if mesh.data().indices.is_empty() {
                continue;
            }
            self.ensure_model_pipes(gpu);
            let key = self.generated.ensure(gpu, mesh);
            let (model, normal) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            let (uniform, dbl, blend) =
                mesh_uniform(model, normal, None, Some(inst.material), false);
            let job = MeshJob {
                draw_idx: draws.len() as u32,
                mesh: ModelKey::Generated(key),
                submesh: 0,
                lod_idx: 0,
                mat_idx: None,
                dbl,
                cast: inst.cast_shadows && !blend,
            };
            draws.push(uniform);
            if blend {
                blend_draws.push((inst.cam_space_z, BlendDraw::Mesh(job)));
            } else {
                jobs.push(job);
            }
        }
    }
}

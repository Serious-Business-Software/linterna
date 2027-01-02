//! Meshes that games make while they run. Each is uploaded as a model with one part, and the pipelines of the packed
//! models draw it, so light, shadows, fog and order are the same for both.

use super::cuts::Detail;
use super::generated_corners::{corners, float};
use super::models::{CachedModel3d, CachedSubmesh3d, MeshJob, ModelKey, gpu_buf, mesh_uniform};
use super::pipelines::{DrawUniform3d, Renderer3d};
use super::rigged::upload_rigged;
use super::sight::{Jobs, Sight};
use super::{BlendDraw, model_and_normal};
use crate::gpu::Gpu;
use assets3d::l3d2_meta::LodRange3d;
use assets3d::l3d2_types::VertexFormatId;
use fixed::{Fx, StateHash};
use game::d3::{
    DrawItem3d, DrawList3d, GeneratedMesh3d, Mesh3dId, MeshData3d, PackedTextures3d, RiggedMesh3d,
};
use render_core::frame3d::{Frame3d, Instance3d};
use render_core::view3d::Box3;
use std::collections::{HashMap, HashSet};
use wgpu::{BufferUsages, IndexFormat};

/// What a mesh was made from, and which of the meshes with the same number it is.
pub(super) type GeneratedKey = ([u32; 2], u32);

/// After this many frames in a row without a mesh, its memory is released.
const KEPT_FRAMES: u8 = 2;

/// What an uploaded mesh was made from.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Made {
    Plain(GeneratedMesh3d),
    Rigged(RiggedMesh3d),
}

impl std::hash::Hash for Made {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let StateHash { a, b } = self.id();
        [a, b].hash(state);
    }
}

impl From<RiggedMesh3d> for Made {
    fn from(mesh: RiggedMesh3d) -> Made {
        Made::Rigged(mesh)
    }
}

impl Made {
    fn id(&self) -> StateHash {
        match self {
            Made::Plain(mesh) => mesh.id(),
            Made::Rigged(mesh) => mesh.id(),
        }
    }

    fn data(&self) -> &MeshData3d {
        match self {
            Made::Plain(mesh) => mesh.data(),
            Made::Rigged(mesh) => mesh.mesh().data(),
        }
    }
}

struct Entry {
    made: Made,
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
    /// The levels of detail that the game gave for a mesh, whether it is there now or not.
    levels: HashMap<Made, Vec<(Fx, Vec<u32>)>>,
    uploads: u64,
    /// Textures that a mesh asked for and no pack has, each named once.
    missing: HashSet<(usize, u16, u16)>,
    messages: Vec<String>,
}

impl GeneratedCache3d {
    pub fn get(&self, key: GeneratedKey) -> Option<&CachedModel3d> {
        self.entries.get(&key).map(|e| &e.model)
    }

    /// Uploads a mesh unless one with the same numbers is there. Nothing is ever dropped here, however many there are.
    pub fn ensure(&mut self, gpu: &Gpu, made: Made) -> GeneratedKey {
        let StateHash { a, b } = made.id();
        let mut key = ([a, b], 0);
        while let Some(entry) = self.entries.get_mut(&key) {
            if entry.made == made {
                // The game may have made an equal mesh again. Its own copy is quicker to know in the next frame.
                entry.made = made;
                entry.unused = 0;
                return key;
            }
            key.1 += 1;
        }
        let (model, bytes) = match &made {
            Made::Plain(mesh) => upload(gpu, mesh.data()),
            Made::Rigged(mesh) => {
                let levels = self.levels.get(&made);
                upload_rigged(gpu, mesh, levels.map_or(&[], Vec::as_slice))
            }
        };
        self.uploads += 1;
        let entry = Entry {
            made,
            model,
            bytes,
            unused: 0,
        };
        self.entries.insert(key, entry);
        key
    }

    /// Keeps a mesh, if it is there, for a frame in which the game draws it out of view.
    pub fn keep(&mut self, made: &Made) {
        let StateHash { a, b } = made.id();
        let mut key = ([a, b], 0);
        while let Some(entry) = self.entries.get_mut(&key) {
            if entry.made == *made {
                entry.unused = 0;
                return;
            }
            key.1 += 1;
        }
    }

    /// The lines between the corners of a mesh, for the wireframe capture.
    pub fn ensure_edges(&mut self, gpu: &Gpu, key: GeneratedKey) {
        if let Some(entry) = self.entries.get_mut(&key) {
            let part = &mut entry.model.submeshes[0];
            if part.edge_buffer.is_none() {
                part.set_edges(&gpu.device, &entry.made.data().indices);
            }
        }
    }

    pub fn finish_frame(&mut self) {
        self.entries.retain(|_, e| {
            e.unused += 1;
            e.unused <= KEPT_FRAMES
        });
    }
}

/// The mesh as a model with one part and no material, and how many bytes it takes.
pub(super) fn upload(gpu: &Gpu, data: &MeshData3d) -> (CachedModel3d, u64) {
    let vertices = corners(data);
    let (bytes, format) = (bytemuck::cast_slice(&vertices), VertexFormatId::Static32);
    CachedModel3d::of_part(part_of(gpu, data, &data.indices, bytes, format))
}

/// The only part of a mesh with these vertices. `indices` may have those of its levels of detail after its own.
pub(super) fn part_of(
    gpu: &Gpu,
    data: &MeshData3d,
    indices: &[u32],
    vertices: &[u8],
    vertex_format: VertexFormatId,
) -> CachedSubmesh3d {
    let buffer = |bytes: &[u8], usage| gpu_buf(&gpu.device, bytes, usage);
    // The number 65,535 as a 16-bit index starts a new strip in WebGL2, which cannot be turned off there.
    let (index_buffer, index_format) = if data.positions.len() <= usize::from(u16::MAX) {
        let short: Vec<u16> = indices.iter().map(|&i| i as u16).collect();
        let bytes = bytemuck::cast_slice(&short);
        (buffer(bytes, BufferUsages::INDEX), IndexFormat::Uint16)
    } else {
        let bytes = bytemuck::cast_slice(indices);
        (buffer(bytes, BufferUsages::INDEX), IndexFormat::Uint32)
    };
    let index_count = data.indices.len() as u32;
    CachedSubmesh3d {
        vertex_buffer: buffer(vertices, BufferUsages::VERTEX),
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
        around: Box3::around(data.positions.iter().map(|v| [v.x, v.y, v.z].map(float)))
            .unwrap_or(Box3::EVERYWHERE),
        edge_count: 0,
        vertex_format,
        material: None,
        group: 0,
        bone_palette: Vec::new(),
        morph_base: None,
        morph_targets: Vec::new(),
        moves: Default::default(),
        clusters: None,
        streamed: None,
    }
}

impl CachedModel3d {
    /// A model with one part and no material, and how many bytes it takes.
    pub(super) fn of_part(part: CachedSubmesh3d) -> (CachedModel3d, u64) {
        let bytes = part.vertex_buffer.size() + part.index_buffer.size();
        let model = CachedModel3d {
            damage: None,
            submeshes: vec![part],
            materials: Vec::new(),
        };
        (model, bytes)
    }
}

/// A ball around a mesh as it is drawn, with the room that the shadow map leaves around every item.
pub(super) fn ball_around(around: Box3, model: &[[f32; 4]; 4], scale: [f32; 3]) -> ([f32; 3], f32) {
    let [x, y, z] = around.middle;
    let middle =
        [0, 1, 2].map(|r| model[0][r] * x + model[1][r] * y + model[2][r] * z + model[3][r]);
    let half = [0, 1, 2].map(|k| around.half[k] * scale[k]);
    (middle, half[0].hypot(half[1]).hypot(half[2]) + 2.0)
}

fn ball(mesh: &GeneratedMesh3d, model: &[[f32; 4]; 4], scale: [f32; 3]) -> Option<([f32; 3], f32)> {
    let [low, high] = mesh.bounds()?.map(|v| [v.x, v.y, v.z].map(float));
    let around = Box3 {
        middle: [0, 1, 2].map(|k| (low[k] + high[k]) * 0.5),
        half: [0, 1, 2].map(|k| (high[k] - low[k]) * 0.5),
    };
    Some(ball_around(around, model, scale))
}

impl Renderer3d {
    /// Gives a rigged mesh levels of detail: lists of triangles between the same positions, each with the distance from
    /// which a picture 720 pixels high shows it, as for the levels of a packed model. Each must be farther than the one
    /// before and have fewer triangles. They stay, and so does the mesh, until other levels or an empty list replace them.
    /// When something is wrong with one, nothing changes. A mesh that is in use is uploaded again, so call it while
    /// loading.
    pub fn set_rigged_lods(
        &mut self,
        mesh: &RiggedMesh3d,
        levels: Vec<(Fx, Vec<u32>)>,
    ) -> anyhow::Result<()> {
        let data = mesh.mesh().data();
        let mut last = (Fx::ZERO, data.indices.len());
        let mut total = last.1;
        for (i, (distance, indices)) in levels.iter().enumerate() {
            let known = |&i: &u32| (i as usize) < data.positions.len();
            anyhow::ensure!(
                *distance > last.0,
                "level {i} is not farther than the one before"
            );
            anyhow::ensure!(
                !indices.is_empty() && indices.len() < last.1,
                "level {i} does not have fewer triangles than the one before"
            );
            anyhow::ensure!(
                indices.len().is_multiple_of(3) && indices.iter().all(known),
                "level {i} is not a list of triangles between the positions of the mesh"
            );
            last = (*distance, indices.len());
            total += last.1;
        }
        anyhow::ensure!(
            total <= GeneratedMesh3d::MAX_INDICES,
            "the levels and the mesh have {total} indices, more than one mesh may"
        );
        let (made, cache) = (Made::Rigged(mesh.clone()), &mut self.generated);
        cache.entries.retain(|_, entry| entry.made != made);
        if levels.is_empty() {
            cache.levels.remove(&made);
        } else {
            cache.levels.insert(made, levels);
        }
        Ok(())
    }

    pub fn generated_stats(&self) -> GeneratedStats3d {
        GeneratedStats3d {
            meshes: self.generated.entries.len(),
            bytes: self.generated.entries.values().map(|e| e.bytes).sum(),
            uploads: self.generated.uploads,
        }
    }

    /// What went wrong with generated meshes since the last call, each thing once.
    pub fn take_generated_messages(&mut self) -> Vec<String> {
        std::mem::take(&mut self.generated.messages)
    }

    /// The material of a packed model whose textures a mesh looks up, or says once that there is none.
    pub(super) fn packed_textures(
        &mut self,
        gpu: &Gpu,
        t: PackedTextures3d,
    ) -> Option<(Mesh3dId, usize)> {
        let part = usize::from(t.submesh);
        let found = self
            .ensure_model(gpu, t.model)
            .and_then(|m| m.submeshes.get(part)?.material);
        let key = (t.model.pack as *const _ as usize, t.model.index, t.submesh);
        if found.is_none() && self.generated.missing.insert(key) {
            let (index, part) = (t.model.index, t.submesh);
            self.generated.messages.push(format!(
                "render: generated mesh without textures: model {index} has none in part {part}"
            ));
        }
        Some((t.model, usize::from(found?)))
    }

    /// The uploaded form of a generated mesh or a blob, or `None` when it is neither or has no triangles.
    pub(super) fn ensure_made(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &Frame3d,
        inst: &Instance3d,
    ) -> Option<ModelKey> {
        let mesh = match &list.items()[inst.item_index as usize].2 {
            DrawItem3d::GeneratedMesh { mesh, .. } => mesh,
            DrawItem3d::Blob { colors, .. } => return self.ensure_blob(gpu, f3d, inst, colors),
            _ => return None,
        };
        if mesh.data().indices.is_empty() {
            return None;
        }
        self.ensure_model_pipes(gpu);
        Some(ModelKey::Generated(
            self.generated.ensure(gpu, Made::Plain(mesh.clone())),
        ))
    }

    /// Uploads the generated meshes and blobs of a camera's picture and lists their draws, and the balls that cast shadows.
    pub(super) fn pack_generated(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &Frame3d,
        sight: &mut Sight,
        (draws, blend_draws, jobs): (
            &mut Vec<DrawUniform3d>,
            &mut Vec<(f32, BlendDraw)>,
            &mut Jobs<MeshJob>,
        ),
        bounds: &mut Vec<([f32; 3], f32)>,
    ) {
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            let item = &list.items()[inst.item_index as usize].2;
            let textures = match item {
                DrawItem3d::GeneratedMesh { textures, .. } => *textures,
                DrawItem3d::Blob { .. } => None,
                _ => continue,
            };
            let Some(key) = self.ensure_made(gpu, list, f3d, inst) else {
                continue;
            };
            let mat = textures.and_then(|t| self.packed_textures(gpu, t));
            let (model, normal) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            let cached = mat.and_then(|(id, i)| self.model_cache.get(id)?.materials.get(i));
            let (uniform, dbl, blend) =
                mesh_uniform(model, normal, cached, Some(inst.material), false);
            let around = self.uploaded(key).map(|m| m.submeshes[0].around);
            if inst.cast_shadows {
                bounds.extend(match item {
                    DrawItem3d::GeneratedMesh { mesh, .. } => ball(mesh, &model, inst.scale),
                    _ => around.map(|around| ball_around(around, &model, inst.scale)),
                });
            }
            let place = around.unwrap_or(Box3::EVERYWHERE).placed(&model);
            let shown = sight.shows(&place, inst.cast_shadows && !blend);
            if blend && !shown.seen {
                sight.hidden.push(inst.cam_space_z);
            }
            if shown.nowhere() {
                continue;
            }
            let job = MeshJob {
                draw_idx: draws.len() as u32,
                mesh: key,
                submesh: 0,
                detail: Detail::Level(0),
                mat,
                dbl,
            };
            draws.push(uniform);
            if blend {
                blend_draws.push((inst.cam_space_z, BlendDraw::Mesh(job)));
            } else {
                jobs.add(job, shown);
            }
        }
    }
}

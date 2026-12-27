//! Virtualized Micropolygon Geometry (Nanite-style Hierarchical Cluster DAG) GPU streaming
//! page cache, Karis screen-space pixel-error cut, batched per-page indexed rasterization,
//! and shadow pipelines. `#![forbid(unsafe_code)]`.

use super::model_and_normal;
use super::pipelines::Renderer3d;
use super::skin::{SKIN_STRIDE, SkinUniform3d, build_skin_uniform};
use crate::gpu::Gpu;
use game::d3::{
    ClusterCutQuery, ClusterCutStats, ClusterHierarchy, ClusterRenderMode, LNAN_FLAG_DOUBLE_SIDED,
    LNAN_VERTEX_BYTES, evaluate_cluster_cut, extract_frustum_planes, parse_lnan_hierarchy,
};
use render_core::frame3d::{BoneMat3x4, ClusterMeshSource, Frame3d};
use render_core::palette::srgb_to_linear;
use std::collections::HashMap;
use std::mem::size_of;
use std::num::NonZeroU64;
use std::sync::Arc;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, TextureFormat,
};

pub const NANITE_WGSL: &str = include_str!("nanite.wgsl");
pub const NANITE_SHADOW_WGSL: &str = include_str!("nanite_shadow.wgsl");
pub const NANITE_DRAW_STRIDE: u64 = 256;

/// Bounded GPU streaming residency pool cap (evicts least-recently-used non-root pages dynamically!).
const MAX_RESIDENT_PAGES: usize = 1024;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct NaniteVertex3d {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub rgba_u32: u32,
    pub pbr_u32: u32,
    pub em_u32: u32,
    pub skin_u32: u32,
    pub cluster_meta: u32,
    pub micro_seed: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct NaniteDrawUniform3d {
    pub model: [[f32; 4]; 4],
    pub normal_cols: [[f32; 4]; 3],
    pub tint: [f32; 4],
    pub params: [f32; 4], // (mode, has_skin, inst_hash, micro_scale)
    pub prev_model: [[f32; 4]; 4],
    pub _pad: [[f32; 4]; 3],
}

pub struct ResidentPage {
    vertex_buf: Buffer,
    cpu_indices: Vec<u32>,
    last_used_frame: u64,
    pinned: bool,
}

pub enum ClusterBlob {
    Static(&'static [u8]),
    Dynamic(Arc<[u8]>),
}

impl ClusterBlob {
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Static(s) => s,
            Self::Dynamic(a) => a,
        }
    }
}

pub struct CachedClusterAsset {
    pub hier: ClusterHierarchy,
    pub blob: ClusterBlob,
}

pub struct NanitePageDraw {
    pub asset_key: (usize, u64),
    pub page_index: u32,
    pub draw_index: u32,
    pub skin_index: u32,
    pub index_start: u32,
    pub index_count: u32,
    pub double_sided: bool,
    pub cast_shadows: bool,
}

pub struct NaniteFrameBatch {
    pub main_draws: Vec<NanitePageDraw>,
    pub shadow_draws: Vec<NanitePageDraw>,
    pub curr_models: HashMap<u32, [[f32; 4]; 4]>,
    pub stats: ClusterCutStats,
}

pub struct NanitePipes3d {
    pub main_cull: wgpu::RenderPipeline,
    pub main_nocull: wgpu::RenderPipeline,
    pub shadow_pipe: wgpu::RenderPipeline,
    pub(super) draw_layout: BindGroupLayout,
    draw_buf: Buffer,
    draw_cap: usize,
    skin_buf: Buffer,
    skin_cap: usize,
    draw_group: BindGroup,
    dyn_index_buf: Buffer,
    dyn_index_cap: usize,
    assets: HashMap<(usize, u64), CachedClusterAsset>,
    /// Bounded LRU streaming cache keyed by `(pack_ptr_or_0, mesh_id_or_dyn_key, page_idx)`.
    resident_pages: HashMap<(usize, u64, u32), ResidentPage>,
    frame_counter: u64,
    scratch_active: Vec<u32>,
    scratch_indices: Vec<u32>,
    scratch_page_buckets: HashMap<u32, Vec<u32>>,
}

pub(super) const NANITE_VERT_ATTRS: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x3,
    2 => Uint32,
    3 => Uint32,
    4 => Uint32,
    5 => Uint32,
    6 => Uint32,
    7 => Uint32,
];

const NANITE_SHADOW_ATTRS: [wgpu::VertexAttribute; 2] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: 0,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint32,
        offset: 36,
        shader_location: 5,
    },
];

impl NanitePipes3d {
    pub fn new(
        gpu: &Gpu,
        frame_layout: &BindGroupLayout,
        shadow_layout: &BindGroupLayout,
        hdr_format: TextureFormat,
    ) -> Self {
        assert_eq!(size_of::<NaniteVertex3d>(), LNAN_VERTEX_BYTES);
        assert_eq!(
            size_of::<NaniteDrawUniform3d>(),
            NANITE_DRAW_STRIDE as usize
        );

        let draw_layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("nanite_draw_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: Stages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: true,
                            min_binding_size: NonZeroU64::new(NANITE_DRAW_STRIDE),
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: Stages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: true,
                            min_binding_size: NonZeroU64::new(SKIN_STRIDE),
                        },
                        count: None,
                    },
                ],
            });

        let main_shader = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("nanite_wgsl"),
                source: wgpu::ShaderSource::Wgsl(NANITE_WGSL.into()),
            });
        let shadow_shader = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("nanite_shadow_wgsl"),
                source: wgpu::ShaderSource::Wgsl(NANITE_SHADOW_WGSL.into()),
            });

        let main_pl = gpu
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("nanite_pl"),
                bind_group_layouts: &[Some(frame_layout), Some(&draw_layout), Some(shadow_layout)],
                immediate_size: 0,
            });
        let shadow_pl = gpu
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("nanite_shadow_pl"),
                bind_group_layouts: &[Some(frame_layout), Some(&draw_layout)],
                immediate_size: 0,
            });

        let vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<NaniteVertex3d>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &NANITE_VERT_ATTRS,
        };
        let make_main = |cull: Option<wgpu::Face>, label: &'static str| {
            gpu.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&main_pl),
                    vertex: wgpu::VertexState {
                        module: &main_shader,
                        entry_point: Some("vs_main"),
                        buffers: &[Some(vbuf_layout.clone())],
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &main_shader,
                        entry_point: Some("fs_main"),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: hdr_format,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        cull_mode: cull,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: TextureFormat::Depth24Plus,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::LessEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
        };

        let main_cull = make_main(Some(wgpu::Face::Back), "nanite_main_cull");
        let main_nocull = make_main(None, "nanite_main_nocull");

        let shadow_pipe = gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("nanite_shadow_pipe"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shadow_shader,
                    entry_point: Some("vs_main"),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<NaniteVertex3d>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &NANITE_SHADOW_ATTRS,
                    })],
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 2,
                        slope_scale: 2.0,
                        clamp: 0.0,
                    },
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });

        let draw_cap = 128;
        let skin_cap = 16;
        let dyn_index_cap = 262_144;
        let draw_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("nanite_draw_ubo"),
            size: (draw_cap as u64) * NANITE_DRAW_STRIDE,
            usage: Usages::UNIFORM | Usages::COPY_DST,
            mapped_at_creation: false,
        });
        let skin_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("nanite_skin_ubo"),
            size: (skin_cap as u64) * SKIN_STRIDE,
            usage: Usages::UNIFORM | Usages::COPY_DST,
            mapped_at_creation: false,
        });
        let dyn_index_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("nanite_dyn_ib"),
            size: (dyn_index_cap * 4) as u64,
            usage: Usages::INDEX | Usages::COPY_DST,
            mapped_at_creation: false,
        });
        let draw_group = make_draw_group(gpu, &draw_layout, &draw_buf, &skin_buf);

        Self {
            main_cull,
            main_nocull,
            shadow_pipe,
            draw_layout,
            draw_buf,
            draw_cap,
            skin_buf,
            skin_cap,
            draw_group,
            dyn_index_buf,
            dyn_index_cap,
            assets: HashMap::new(),
            resident_pages: HashMap::new(),
            frame_counter: 0,
            scratch_active: Vec::with_capacity(2048),
            scratch_indices: Vec::with_capacity(262_144),
            scratch_page_buckets: HashMap::new(),
        }
    }

    fn ensure_asset(&mut self, src: &ClusterMeshSource) -> Option<(usize, u64)> {
        match src {
            ClusterMeshSource::Static(id) => {
                let key = (id.pack as *const _ as usize, u64::from(id.index));
                if self.assets.contains_key(&key) {
                    return Some(key);
                }
                let blob = *id.pack.blobs.get(usize::from(id.index))?;
                let hier = parse_lnan_hierarchy(blob)?;
                self.assets.insert(
                    key,
                    CachedClusterAsset {
                        hier,
                        blob: ClusterBlob::Static(blob),
                    },
                );
                Some(key)
            }
            ClusterMeshSource::Dynamic(dyn_blob) => {
                let key = (0usize, dyn_blob.key);
                if self.assets.contains_key(&key) {
                    return Some(key);
                }
                // Evict stale dynamic assets if user hot-swaps many meshes in one session (zero leaks!)
                let dyn_count = self.assets.keys().filter(|(p, _)| *p == 0).count();
                if dyn_count >= 16 {
                    let stale: Vec<(usize, u64)> = self
                        .assets
                        .keys()
                        .copied()
                        .filter(|(p, _)| *p == 0)
                        .collect();
                    for sk in stale {
                        self.assets.remove(&sk);
                        self.resident_pages
                            .retain(|(p, k, _), _| !(*p == sk.0 && *k == sk.1));
                    }
                }
                let hier = parse_lnan_hierarchy(&dyn_blob.bytes)?;
                self.assets.insert(
                    key,
                    CachedClusterAsset {
                        hier,
                        blob: ClusterBlob::Dynamic(Arc::clone(&dyn_blob.bytes)),
                    },
                );
                Some(key)
            }
        }
    }

    /// Streams a cluster page on demand into the bounded LRU GPU residency pool.
    fn ensure_page_resident(
        &mut self,
        gpu: &Gpu,
        asset_key: (usize, u64),
        page_index: u32,
        pinned: bool,
    ) -> bool {
        let pkey = (asset_key.0, asset_key.1, page_index);
        if let Some(rp) = self.resident_pages.get_mut(&pkey) {
            rp.last_used_frame = self.frame_counter;
            if pinned {
                rp.pinned = true;
            }
            return true;
        }

        // Evict coldest non-pinned page if LRU GPU cache is at capacity
        if self.resident_pages.len() >= MAX_RESIDENT_PAGES
            && let Some(victim) = self
                .resident_pages
                .iter()
                .filter(|(_, p)| !p.pinned)
                .min_by_key(|(_, p)| p.last_used_frame)
                .map(|(k, _)| *k)
        {
            self.resident_pages.remove(&victim);
        }

        let Some(asset) = self.assets.get(&asset_key) else {
            return false;
        };
        let Some(pd) = asset.hier.pages.get(page_index as usize) else {
            return false;
        };

        let blob_bytes = asset.blob.as_slice();
        let v_start = pd.byte_offset as usize;
        let v_bytes = (pd.vert_count as usize) * LNAN_VERTEX_BYTES;
        let i_start = v_start + v_bytes;
        let i_count = pd.index_count as usize;
        let i_bytes = i_count * 4;
        if i_start + i_bytes > blob_bytes.len() {
            return false;
        }

        let vertex_buf = gpu.device.create_buffer_init(&BufferInitDescriptor {
            label: Some("nanite_page_vb"),
            contents: &blob_bytes[v_start..v_start + v_bytes],
            usage: Usages::VERTEX,
        });

        let ib_slice = &blob_bytes[i_start..i_start + i_bytes];
        let mut cpu_indices = Vec::with_capacity(i_count);
        for chunk in ib_slice.chunks_exact(4) {
            cpu_indices.push(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }

        self.resident_pages.insert(
            pkey,
            ResidentPage {
                vertex_buf,
                cpu_indices,
                last_used_frame: self.frame_counter,
                pinned,
            },
        );
        true
    }

    fn ensure_capacities(&mut self, gpu: &Gpu, draws: usize, skins: usize, indices: usize) {
        let mut rebuild_bg = false;
        if draws > self.draw_cap {
            self.draw_cap = draws.next_power_of_two();
            self.draw_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("nanite_draw_ubo"),
                size: (self.draw_cap as u64) * NANITE_DRAW_STRIDE,
                usage: Usages::UNIFORM | Usages::COPY_DST,
                mapped_at_creation: false,
            });
            rebuild_bg = true;
        }
        if skins > self.skin_cap {
            self.skin_cap = skins.next_power_of_two();
            self.skin_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("nanite_skin_ubo"),
                size: (self.skin_cap as u64) * SKIN_STRIDE,
                usage: Usages::UNIFORM | Usages::COPY_DST,
                mapped_at_creation: false,
            });
            rebuild_bg = true;
        }
        if rebuild_bg {
            self.draw_group =
                make_draw_group(gpu, &self.draw_layout, &self.draw_buf, &self.skin_buf);
        }
        if indices > self.dyn_index_cap {
            self.dyn_index_cap = indices.next_power_of_two();
            self.dyn_index_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("nanite_dyn_ib"),
                size: (self.dyn_index_cap * 4) as u64,
                usage: Usages::INDEX | Usages::COPY_DST,
                mapped_at_creation: false,
            });
        }
    }

    pub fn draw_shadow<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, batch: &NaniteFrameBatch) {
        if batch.shadow_draws.is_empty() {
            return;
        }
        pass.set_pipeline(&self.shadow_pipe);
        pass.set_index_buffer(self.dyn_index_buf.slice(..), wgpu::IndexFormat::Uint32);
        for d in &batch.shadow_draws {
            if let Some(rp) = self
                .resident_pages
                .get(&(d.asset_key.0, d.asset_key.1, d.page_index))
            {
                pass.set_bind_group(
                    1,
                    &self.draw_group,
                    &[
                        d.draw_index * NANITE_DRAW_STRIDE as u32,
                        d.skin_index * SKIN_STRIDE as u32,
                    ],
                );
                pass.set_vertex_buffer(0, rp.vertex_buf.slice(..));
                pass.draw_indexed(d.index_start..(d.index_start + d.index_count), 0, 0..1);
            }
        }
    }

    pub fn draw_main<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, batch: &NaniteFrameBatch) {
        self.draw_main_with_pipes(pass, batch, &self.main_cull, &self.main_nocull);
    }

    pub fn draw_main_with_pipes<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        batch: &NaniteFrameBatch,
        cull_pipe: &'a wgpu::RenderPipeline,
        nocull_pipe: &'a wgpu::RenderPipeline,
    ) {
        if batch.main_draws.is_empty() {
            return;
        }
        pass.set_index_buffer(self.dyn_index_buf.slice(..), wgpu::IndexFormat::Uint32);
        let mut last_dbl: Option<bool> = None;
        for d in &batch.main_draws {
            if last_dbl != Some(d.double_sided) {
                pass.set_pipeline(if d.double_sided {
                    nocull_pipe
                } else {
                    cull_pipe
                });
                last_dbl = Some(d.double_sided);
            }
            if let Some(rp) = self
                .resident_pages
                .get(&(d.asset_key.0, d.asset_key.1, d.page_index))
            {
                pass.set_bind_group(
                    1,
                    &self.draw_group,
                    &[
                        d.draw_index * NANITE_DRAW_STRIDE as u32,
                        d.skin_index * SKIN_STRIDE as u32,
                    ],
                );
                pass.set_vertex_buffer(0, rp.vertex_buf.slice(..));
                pass.draw_indexed(d.index_start..(d.index_start + d.index_count), 0, 0..1);
            }
        }
    }
}

fn make_draw_group(
    gpu: &Gpu,
    layout: &BindGroupLayout,
    draw_buf: &Buffer,
    skin_buf: &Buffer,
) -> BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("nanite_draw_bg"),
        layout,
        entries: &[
            Bge {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: draw_buf,
                    offset: 0,
                    size: NonZeroU64::new(NANITE_DRAW_STRIDE),
                }),
            },
            Bge {
                binding: 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: skin_buf,
                    offset: 0,
                    size: NonZeroU64::new(SKIN_STRIDE),
                }),
            },
        ],
    })
}

fn extract_proj_y(vp: &[[f32; 4]; 4], cam_rot: &[[f32; 4]; 4]) -> f32 {
    // proj = vp * cam_rot => proj[1][1] = dot(vp_row1, cam_rot_col1)
    let py = vp[0][1] * cam_rot[1][0]
        + vp[1][1] * cam_rot[1][1]
        + vp[2][1] * cam_rot[1][2]
        + vp[3][1] * cam_rot[1][3];
    py.abs().max(0.5)
}

/// Evaluates the Karis screen-space pixel-error cluster DAG cut for all `ClusterInstance3d`
/// items in `f3d`, streams required cluster pages into the bounded GPU cache, and builds
/// batched per-page indexed draws for both main opaque PBR and orthographic shadow passes.
pub fn prepare_clusters(
    renderer: &mut Renderer3d,
    gpu: &Gpu,
    f3d: &Frame3d,
    shadow_bounds: &mut Vec<([f32; 3], f32)>,
) -> NaniteFrameBatch {
    let empty = NaniteFrameBatch {
        main_draws: Vec::new(),
        shadow_draws: Vec::new(),
        curr_models: HashMap::new(),
        stats: ClusterCutStats::default(),
    };
    if f3d.clusters.is_empty() {
        return empty;
    }

    if renderer.nanite_pipes.is_none() {
        renderer.nanite_pipes = Some(NanitePipes3d::new(
            gpu,
            &renderer.frame_layout,
            &renderer.shadow_layout,
            renderer.hdr_format,
        ));
    }

    let prev_models_snapshot: HashMap<u32, [[f32; 4]; 4]> = renderer
        .neural_pipes
        .as_ref()
        .map(|np| np.prev_models.clone())
        .unwrap_or_default();
    let pipes = renderer.nanite_pipes.as_mut().expect("just initialized");
    pipes.frame_counter = pipes.frame_counter.wrapping_add(1);
    pipes.scratch_indices.clear();

    let frustum = extract_frustum_planes(&f3d.camera_view_proj);
    let proj_y = extract_proj_y(&f3d.camera_view_proj, &f3d.camera_rot);
    let vp_h = (f3d.viewport_px[3] as f32).max(1.0);
    let proj_pixels_per_rad = 0.5 * vp_h * proj_y;

    let mut draw_ubos: Vec<NaniteDrawUniform3d> = Vec::with_capacity(f3d.clusters.len());
    let mut curr_models: HashMap<u32, [[f32; 4]; 4]> = HashMap::with_capacity(f3d.clusters.len());
    let mut skin_ubos: Vec<SkinUniform3d> = vec![build_skin_uniform(&[], &[])];
    let mut skin_map: HashMap<u32, u32> = HashMap::new();
    let mut main_draws = Vec::new();
    let mut shadow_draws = Vec::new();
    let mut total_stats = ClusterCutStats::default();

    for inst in &f3d.clusters {
        let Some(asset_key) = pipes.ensure_asset(&inst.mesh) else {
            continue;
        };
        let (double_sided, bound_radius, lod_count) = {
            let h = &pipes.assets[&asset_key].hier.header;
            (
                (h.flags & LNAN_FLAG_DOUBLE_SIDED) != 0,
                h.bound_radius,
                h.lod_count,
            )
        };

        if inst.cast_shadows {
            let max_s = inst.scale[0]
                .abs()
                .max(inst.scale[1].abs())
                .max(inst.scale[2].abs());
            shadow_bounds.push((inst.cam_rel_pos, bound_radius * max_s));
        }

        // 1. Run exact Karis DAG screen-space pixel-error cut
        pipes.scratch_active.clear();
        let inst_stats = {
            let hier = &pipes.assets[&asset_key].hier;
            let q = ClusterCutQuery {
                cam_rel_pos: inst.cam_rel_pos,
                rot: inst.rot,
                scale: inst.scale,
                frustum: &frustum,
                proj_pixels_per_rad,
                pixel_error_target: inst.pixel_error_target,
                skinned: inst.palette_index.is_some(),
            };
            evaluate_cluster_cut(hier, &q, &mut pipes.scratch_active)
        };
        total_stats.accumulate(&inst_stats);

        let draw_index = draw_ubos.len() as u32;
        let (model, normal_cols) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
        let rgba = inst.tint.rgba();
        let tint = [
            srgb_to_linear(rgba.r),
            srgb_to_linear(rgba.g),
            srgb_to_linear(rgba.b),
            f32::from(rgba.a) / 255.0,
        ];
        let mode_f = match inst.mode {
            ClusterRenderMode::Pbr => 0.0,
            ClusterRenderMode::ClusterColors => 1.0,
            ClusterRenderMode::LodHeatmap => 2.0,
        };
        let skin_index = match inst.palette_index {
            Some(pi) => *skin_map.entry(pi).or_insert_with(|| {
                let pal: &[BoneMat3x4] = f3d
                    .skin_palettes
                    .get(pi as usize)
                    .map_or(&[], Vec::as_slice);
                let si = skin_ubos.len() as u32;
                skin_ubos.push(build_skin_uniform(pal, &[]));
                si
            }),
            None => 0,
        };
        // Scale procedural micro-relief inversely for massive world meshes like terrain (>20m radius)
        let micro_scale = if bound_radius > 20.0 { 0.08 } else { 1.0 };
        curr_models.insert(inst.draw_id, model);
        let prev_model = prev_models_snapshot
            .get(&inst.draw_id)
            .copied()
            .unwrap_or_else(|| {
                model_and_normal(inst.prev_cam_rel_pos, inst.prev_rot, inst.prev_scale).0
            });
        draw_ubos.push(NaniteDrawUniform3d {
            model,
            normal_cols,
            tint,
            params: [
                mode_f,
                if inst.palette_index.is_some() {
                    1.0
                } else {
                    0.0
                },
                (inst.draw_id & 0xFFFF) as f32,
                micro_scale,
            ],
            prev_model,
            _pad: [[0.0; 4]; 3],
        });

        // 2. Group active clusters by streaming page & dynamically stream pages on demand!
        pipes.scratch_page_buckets.clear();
        {
            let clusters = &pipes.assets[&asset_key].hier.clusters;
            for &ci in &pipes.scratch_active {
                let c = &clusters[ci as usize];
                pipes
                    .scratch_page_buckets
                    .entry(c.page_index)
                    .or_default()
                    .push(ci);
            }
        }
        let mut page_list: Vec<(u32, Vec<u32>)> = pipes.scratch_page_buckets.drain().collect();
        page_list.sort_by_key(|(pi, _)| *pi);

        for (page_index, c_indices) in page_list {
            let is_root_page = {
                let clusters = &pipes.assets[&asset_key].hier.clusters;
                c_indices
                    .iter()
                    .any(|&ci| clusters[ci as usize].lod_level + 1 >= lod_count)
            };
            if !pipes.ensure_page_resident(gpu, asset_key, page_index, is_root_page) {
                continue;
            }
            let index_start = pipes.scratch_indices.len() as u32;
            let clusters = &pipes.assets[&asset_key].hier.clusters;
            let rp = &pipes.resident_pages[&(asset_key.0, asset_key.1, page_index)];
            for ci in c_indices {
                let c = &clusters[ci as usize];
                let s = c.index_offset as usize;
                let e = s + (c.tri_count as usize) * 3;
                if e <= rp.cpu_indices.len() {
                    pipes
                        .scratch_indices
                        .extend_from_slice(&rp.cpu_indices[s..e]);
                }
            }
            let index_count = (pipes.scratch_indices.len() as u32) - index_start;
            if index_count > 0 {
                main_draws.push(NanitePageDraw {
                    asset_key,
                    page_index,
                    draw_index,
                    skin_index,
                    index_start,
                    index_count,
                    double_sided,
                    cast_shadows: inst.cast_shadows,
                });
            }
        }

        // 3. Fast Shadow Pass: select coarsest-suitable shadow LOD (LOD min(1, lod_count-1)) so shadows stay crisp & fast!
        if inst.cast_shadows {
            let shadow_lod = if lod_count > 2 { 1 } else { 0 };
            pipes.scratch_page_buckets.clear();
            {
                let clusters = &pipes.assets[&asset_key].hier.clusters;
                for (ci, c) in clusters.iter().enumerate() {
                    if c.lod_level == shadow_lod {
                        pipes
                            .scratch_page_buckets
                            .entry(c.page_index)
                            .or_default()
                            .push(ci as u32);
                    }
                }
            }
            let mut spages: Vec<(u32, Vec<u32>)> = pipes.scratch_page_buckets.drain().collect();
            spages.sort_by_key(|(pi, _)| *pi);
            for (page_index, c_indices) in spages {
                if !pipes.ensure_page_resident(gpu, asset_key, page_index, true) {
                    continue;
                }
                let index_start = pipes.scratch_indices.len() as u32;
                let clusters = &pipes.assets[&asset_key].hier.clusters;
                let rp = &pipes.resident_pages[&(asset_key.0, asset_key.1, page_index)];
                for ci in c_indices {
                    let c = &clusters[ci as usize];
                    let s = c.index_offset as usize;
                    let e = s + (c.tri_count as usize) * 3;
                    if e <= rp.cpu_indices.len() {
                        pipes
                            .scratch_indices
                            .extend_from_slice(&rp.cpu_indices[s..e]);
                    }
                }
                let index_count = (pipes.scratch_indices.len() as u32) - index_start;
                if index_count > 0 {
                    shadow_draws.push(NanitePageDraw {
                        asset_key,
                        page_index,
                        draw_index,
                        skin_index,
                        index_start,
                        index_count,
                        double_sided,
                        cast_shadows: true,
                    });
                }
            }
        }
    }

    if !draw_ubos.is_empty() {
        pipes.ensure_capacities(
            gpu,
            draw_ubos.len(),
            skin_ubos.len(),
            pipes.scratch_indices.len().max(1),
        );
        gpu.queue
            .write_buffer(&pipes.draw_buf, 0, bytemuck::cast_slice(&draw_ubos));
        gpu.queue
            .write_buffer(&pipes.skin_buf, 0, bytemuck::cast_slice(&skin_ubos));
        if !pipes.scratch_indices.is_empty() {
            gpu.queue.write_buffer(
                &pipes.dyn_index_buf,
                0,
                bytemuck::cast_slice(&pipes.scratch_indices),
            );
        }
    }

    NaniteFrameBatch {
        main_draws,
        shadow_draws,
        curr_models,
        stats: total_stats,
    }
}

//! GPU uniform layouts, 7-primitive vertex/index/edge caches, and lazy `Depth24Plus` state.

use crate::gpu::Gpu;
use fixed::Fx;
use game::d3::{Effects3d, Primitive3d, Tonemap3d};
use game::render::Detail;
use render_core::frame3d::Frame3d;
use render_core::mesh3d_gen::{GeneratedMesh3d, Vertex3d, generate_primitive_mesh};
use render_core::view3d::Box3;
use std::collections::{BTreeSet, HashMap};
use std::mem::size_of;
use std::num::NonZeroU64;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayout, ShaderStages as Stages, Texture, TextureFormat, TextureView,
};

const INITIAL_DRAWS: usize = 64;
pub(super) const DRAW_STRIDE: u64 = 256;
pub const SHADERS_3D_WGSL: &str = concat!(
    include_str!("shaders.wgsl"),
    "\n",
    include_str!("visibility.wgsl")
);
pub const SHADOW_3D_WGSL: &str = include_str!("shadow.wgsl");
pub const TONEMAP_3D_WGSL: &str = include_str!("tonemap.wgsl");
pub const BILLBOARD_3D_WGSL: &str = concat!(
    include_str!("billboard.wgsl"),
    "\n",
    include_str!("visibility.wgsl")
);
const VERT_ATTRS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform3d {
    pub view_proj: [[f32; 4]; 4],
    pub cam_rot: [[f32; 4]; 4],
    pub params: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LightsEnvUniform3d {
    pub dir_hemi: [[f32; 4]; 4],
    pub point_pos: [[f32; 4]; 8],
    pub point_color: [[f32; 4]; 8],
    pub spot_dir: [[f32; 4]; 8],
    pub spot_extra: [[f32; 4]; 8],
    /// Fog and sky parameters. The third component of row 1 is 1 when sky reflections are disabled.
    pub fog_sky: [[f32; 4]; 5],
    pub shadow_vp: [[f32; 4]; 4],
    pub shadow_params: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DrawUniform3d {
    pub model: [[f32; 4]; 4],
    pub normal_cols: [[f32; 4]; 3],
    pub base_color: [f32; 4],
    pub emissive: [f32; 4],
    pub params: [f32; 4],
    pub uv_mat: [f32; 4],
    pub uv_off: [f32; 4],
    pub tex_flags: [f32; 4],
    /// Free, but for a material that light goes into, which has its first two (`subsurface.rs`), and for the place of the
    /// bones of a part that is drawn with others, a whole number in the third (`crowd.rs`).
    pub _pad: [[f32; 4]; 3],
}
pub struct GpuMesh3d {
    pub vertex_buffer: Buffer,
    pub index_buffer: Buffer,
    pub index_count: u32,
    pub edge_buffer: Buffer,
    pub edge_count: u32,
    pub around: Box3,
}
/// Diagnostic pictures also read the numbers of the draws as a vertex buffer, where they can.
fn draw_usage(gpu: &Gpu) -> Usages {
    let steps = super::aov::can_step(&gpu.device.limits());
    super::crowd::usage(gpu)
        | if steps {
            Usages::VERTEX
        } else {
            Usages::empty()
        }
}

/// What `tonemap.wgsl` reads for one camera: the first and last pixel of its view, then the tone map and
/// flags for disabling glow and edge smoothing.
type TonemapView = [f32; 8];

pub struct Renderer3d {
    pub color_format: TextureFormat,
    pub hdr_format: TextureFormat,
    pub(super) depth: Option<([u32; 2], Texture, TextureView)>,
    pub(super) hdr: Option<([u32; 2], Texture, TextureView)>,
    pub detail: Detail,
    pub(super) enlarge: Option<super::detail::Enlarge>,
    pub(super) tonemap_views: Vec<(TonemapView, BindGroup)>,
    pub(super) shadow: Option<(u32, Texture, TextureView, BindGroup)>,
    pub(super) primitives: HashMap<Primitive3d, GpuMesh3d>,
    pub(super) atlases: HashMap<usize, (BindGroup, [u32; 2], game::draw::AtlasIndex)>,
    pub terrain: super::terrain::TerrainCache3d,
    pub model_cache: super::models::ModelCache3d,
    pub(super) generated: super::generated::GeneratedCache3d,
    pub(super) fields: super::fields::FieldCache3d,
    pub(super) blobs: super::blobs::BlobCache3d,
    pub(super) model_pipes: Option<super::models::ModelPipelines>,
    pub(super) skin_pipes: Option<super::skin::SkinnedPipelines>,
    pub(super) aov: Option<super::aov::AovPipelines>,
    pub(super) particle_pipes: Option<super::particles::ParticlePipes>,
    pub(super) line_pipes: Option<super::lines::LinePipes>,
    pub(super) splat_pipes: Option<super::splats::SplatPipes>,
    pub(super) lighting: super::lighting::Lighting,
    pub(super) subsurface: super::subsurface::Subsurface,
    pub(super) views: super::sight::Views,
    pub(super) cuts: super::cuts::Cuts,
    pub(super) streaming: super::streaming::Streaming,
    pub last_tonemap_passes: u32,
    pub camera_buf: Buffer,
    pub lights_buf: Buffer,
    pub draw_buf: Buffer,
    pub draw_capacity: usize,
    pub frame_layout: BindGroupLayout,
    pub draw_layout: BindGroupLayout,
    pub shadow_layout: BindGroupLayout,
    pub atlas_layout: BindGroupLayout,
    pub frame_group: BindGroup,
    pub draw_group: BindGroup,
    pub shadow_sampler: wgpu::Sampler,
    pub(super) lamp_shadows: super::LampShadowStats3d,
    pub pipeline_layout: PipelineLayout,
    pub solid_cull: wgpu::RenderPipeline,
    pub solid_nocull: wgpu::RenderPipeline,
    pub blend_cull: wgpu::RenderPipeline,
    pub blend_nocull: wgpu::RenderPipeline,
    pub sky_pipe: wgpu::RenderPipeline,
    pub shadow_pipe: wgpu::RenderPipeline,
    pub tonemap_pipe: wgpu::RenderPipeline,
    pub bb_pipes: [wgpu::RenderPipeline; 3],
}

pub fn vertex_layout_3d() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<Vertex3d>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &VERT_ATTRS,
    }
}
pub fn upload_mesh(dev: &wgpu::Device, label: &str, mesh: &GeneratedMesh3d) -> GpuMesh3d {
    let mut edges = BTreeSet::new();
    for t in mesh.indices.chunks_exact(3) {
        for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
            edges.insert([a.min(b), a.max(b)]);
        }
    }
    let edge_idx: Vec<u16> = edges.into_iter().flat_map(|e| e.into_iter()).collect();
    let mk = |contents, usage| {
        dev.create_buffer_init(&BufferInitDescriptor {
            label: Some(label),
            contents,
            usage,
        })
    };
    GpuMesh3d {
        vertex_buffer: mk(bytemuck::cast_slice(&mesh.vertices), Usages::VERTEX),
        index_buffer: mk(bytemuck::cast_slice(&mesh.indices), Usages::INDEX),
        index_count: mesh.indices.len() as u32,
        edge_buffer: mk(bytemuck::cast_slice(&edge_idx), Usages::INDEX),
        edge_count: edge_idx.len() as u32,
        around: Box3::around(mesh.vertices.iter().map(|v| v.pos)).unwrap_or(Box3::EVERYWHERE),
    }
}
/// For how many draws of one camera to make room, when `needed` are asked for and a buffer has at most `max_buffer` bytes.
/// Stops when they do not fit. A browser with WebGPU would go on without them, so this does not wait for the buffer.
pub fn draw_room(needed: usize, max_buffer: u64) -> usize {
    let most = (max_buffer / DRAW_STRIDE) as usize;
    assert!(
        needed <= most,
        "{needed} things to draw in 3D for one camera, and this device takes at most {most}"
    );
    needed.next_power_of_two().min(most)
}

impl Renderer3d {
    pub fn new(gpu: &Gpu, color_format: TextureFormat) -> Self {
        use Primitive3d::*;
        let dev = &gpu.device;
        let cap = Capsule {
            half_height: Fx(65_536),
            radius: Fx(32_768),
        };
        let primitives = [Box, Sphere, cap, Cylinder, Cone, Ramp, Plane]
            .into_iter()
            .map(|s| (s, upload_mesh(dev, "prim3d", &generate_primitive_mesh(s))))
            .collect();
        let ubo = |l, size| {
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some(l),
                size,
                usage: Usages::UNIFORM | Usages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let camera_buf = ubo("d3_camera", size_of::<CameraUniform3d>() as u64);
        let lights_buf = ubo("d3_lights", size_of::<LightsEnvUniform3d>() as u64);
        let draw_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("d3_draws"),
            size: INITIAL_DRAWS as u64 * DRAW_STRIDE,
            usage: draw_usage(gpu),
            mapped_at_creation: false,
        });
        let vf = Stages::VERTEX_FRAGMENT;
        let ent = |binding, visibility, has_dynamic_offset| {
            let ty = wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset,
                min_binding_size: None,
            };
            wgpu::BindGroupLayoutEntry {
                binding,
                visibility,
                ty,
                count: None,
            }
        };
        let frame_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_frame_layout"),
            entries: &[ent(0, vf, false), ent(1, vf, false)],
        });
        let draw_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_draw_layout"),
            entries: &[ent(0, vf, true)],
        });
        let bge = |binding, resource| Bge { binding, resource };
        let frame_group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_frame_group"),
            layout: &frame_layout,
            entries: &[
                bge(0, camera_buf.as_entire_binding()),
                bge(1, lights_buf.as_entire_binding()),
            ],
        });
        let draw_res = wgpu::BufferBinding {
            buffer: &draw_buf,
            offset: 0,
            size: NonZeroU64::new(DRAW_STRIDE),
        };
        let draw_group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_draw_group"),
            layout: &draw_layout,
            entries: &[bge(0, wgpu::BindingResource::Buffer(draw_res))],
        });
        let pipeline_layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("d3_pipeline_layout"),
            bind_group_layouts: &[Some(&frame_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let shadow_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_shadow_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: Stages::VERTEX_FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: Stages::VERTEX_FRAGMENT,
                    count: None,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                },
            ],
        });
        let shadow_sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("d3_shadow_samp"),
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let solid_pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("d3_solid_pl"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&draw_layout),
                Some(&shadow_layout),
            ],
            immediate_size: 0,
        });
        let hdr_format = crate::compose::effect_format(&crate::compose::device_caps(gpu));
        let mk_sh = |l, s: &str| {
            dev.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(l),
                source: wgpu::ShaderSource::Wgsl(s.into()),
            })
        };
        let (sh, tm_sh, bb_sh) = (
            mk_sh("d3_shaders", SHADERS_3D_WGSL),
            mk_sh("d3_tm", TONEMAP_3D_WGSL),
            mk_sh("d3_bb", BILLBOARD_3D_WGSL),
        );
        let mk_pipe =
            |cull, blend| make_solid_pipeline(dev, &solid_pl, &sh, hdr_format, cull, blend);
        let (solid_cull, solid_nocull) =
            (mk_pipe(Some(wgpu::Face::Back), false), mk_pipe(None, false));
        let (blend_cull, blend_nocull) =
            (mk_pipe(Some(wgpu::Face::Back), true), mk_pipe(None, true));
        let sky_pipe = make_sky_pipe(dev, &pipeline_layout, &sh, hdr_format);
        let shadow_pipe = shape_shadow_pipe(dev, &pipeline_layout, Some(wgpu::Face::Back));
        let atlas_layout = make_atlas_layout(dev);
        let ls = [&frame_layout, &draw_layout, &atlas_layout, &shadow_layout];
        let bb_pipes = [0, 1, 2].map(|i| make_bb_pipe(dev, ls, &bb_sh, hdr_format, i));
        let targets = [Some(color_format.into())];
        let tonemap_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("d3_tm"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &tm_sh,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &tm_sh,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            color_format,
            hdr_format,
            depth: None,
            hdr: None,
            detail: Detail::Full,
            enlarge: None,
            tonemap_views: Vec::new(),
            shadow: None,
            primitives,
            atlases: HashMap::new(),
            terrain: Default::default(),
            model_cache: Default::default(),
            generated: Default::default(),
            fields: Default::default(),
            blobs: Default::default(),
            model_pipes: None,
            skin_pipes: None,
            aov: None,
            particle_pipes: None,
            line_pipes: None,
            splat_pipes: None,
            lighting: Default::default(),
            subsurface: Default::default(),
            views: Default::default(),
            cuts: Default::default(),
            streaming: Default::default(),
            last_tonemap_passes: 0,
            camera_buf,
            lights_buf,
            draw_buf,
            draw_capacity: INITIAL_DRAWS,
            frame_layout,
            draw_layout,
            shadow_layout,
            atlas_layout,
            frame_group,
            draw_group,
            shadow_sampler,
            lamp_shadows: Default::default(),
            pipeline_layout,
            solid_cull,
            solid_nocull,
            blend_cull,
            blend_nocull,
            sky_pipe,
            shadow_pipe,
            tonemap_pipe,
            bb_pipes,
        }
    }

    pub fn ensure_atlas(&mut self, gpu: &Gpu, atlas: &'static game::Atlas) -> [u32; 2] {
        use wgpu::BindingResource as Br;
        let key = atlas as *const game::Atlas as usize;
        if let Some((_, sz, _)) = self.atlases.get(&key) {
            return *sz;
        }
        let pages = crate::atlas::decode_pages(atlas)
            .ok()
            .filter(|p| !p.is_empty());
        let sz = pages.as_ref().map_or([1, 1], |ps| {
            [
                ps.iter().map(|p| p.size[0]).max().unwrap_or(1).max(1),
                ps.iter().map(|p| p.size[1]).max().unwrap_or(1).max(1),
            ]
        });
        let v = crate::atlas::upload_pages(gpu, pages, None);
        let s = gpu.device.create_sampler(&Default::default());
        let e = [
            Bge {
                binding: 0,
                resource: Br::TextureView(&v),
            },
            Bge {
                binding: 1,
                resource: Br::Sampler(&s),
            },
        ];
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.atlas_layout,
            entries: &e,
        });
        self.atlases
            .insert(key, (bg, sz, game::draw::AtlasIndex::new(atlas)));
        sz
    }

    pub fn ensure_draw_capacity(&mut self, gpu: &Gpu, needed: usize) {
        if needed <= self.draw_capacity {
            return;
        }
        self.draw_capacity = draw_room(needed, gpu.device.limits().max_buffer_size);
        self.draw_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("d3_draws"),
            size: self.draw_capacity as u64 * DRAW_STRIDE,
            usage: draw_usage(gpu),
            mapped_at_creation: false,
        });
        let b = wgpu::BufferBinding {
            buffer: &self.draw_buf,
            offset: 0,
            size: NonZeroU64::new(DRAW_STRIDE),
        };
        let entries = [Bge {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(b),
        }];
        self.draw_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_draw_group"),
            layout: &self.draw_layout,
            entries: &entries,
        });
    }

    pub fn has_depth_allocation(&self) -> bool {
        self.depth.is_some()
    }
    pub fn primitive_mesh(&mut self, gpu: &Gpu, shape: Primitive3d) -> &GpuMesh3d {
        self.primitives
            .entry(shape)
            .or_insert_with(|| upload_mesh(&gpu.device, "prim3d", &generate_primitive_mesh(shape)))
    }
    pub fn ensure_depth(&mut self, gpu: &Gpu, size: [u32; 2]) -> &TextureView {
        let sz = [size[0].max(1), size[1].max(1)];
        if self.depth.as_ref().is_some_and(|d| d.0 == sz) {
            return &self.depth.as_ref().expect("checked").2;
        }
        let size = wgpu::Extent3d {
            width: sz[0],
            height: sz[1],
            depth_or_array_layers: 1,
        };
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("d3_depth"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Depth24Plus,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.depth = Some((sz, tex, view));
        &self.depth.as_ref().expect("just set").2
    }
    pub fn ensure_hdr(&mut self, gpu: &Gpu, size: [u32; 2]) {
        let sz = [size[0].max(1), size[1].max(1)];
        if self.hdr.as_ref().is_some_and(|h| h.0 == sz) {
            return;
        }
        let size = wgpu::Extent3d {
            width: sz[0],
            height: sz[1],
            depth_or_array_layers: 1,
        };
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("d3_hdr"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.hdr_format,
            usage,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        self.hdr = Some((sz, tex, view));
        self.tonemap_views.clear();
    }

    /// Cache one bind group per camera for its HDR viewport, tone map and post-effect flags.
    pub(super) fn ensure_tonemap_views(
        &mut self,
        gpu: &Gpu,
        frames: &[Frame3d],
        effects: Effects3d,
    ) {
        let no_glow = f32::from(!effects.glow || !super::detail::detail_cost(self.detail).glow);
        let no_smoothing = f32::from(!effects.smoothing);
        let wanted: Vec<TonemapView> = frames
            .iter()
            .map(|f| {
                let [x, y, w, h] = f.viewport_px.map(|v| v as f32);
                let mode = match f.env.0.tonemap {
                    Tonemap3d::Agx => 0.0,
                    Tonemap3d::Aces => 1.0,
                    Tonemap3d::None => 2.0,
                };
                [
                    x,
                    y,
                    x + w - 1.0,
                    y + h - 1.0,
                    mode,
                    no_glow,
                    no_smoothing,
                    0.0,
                ]
            })
            .collect();
        if self.tonemap_views.iter().map(|v| &v.0).eq(&wanted) {
            return;
        }
        let hdr = &self.hdr.as_ref().expect("the HDR picture is made first").2;
        let layout = self.tonemap_pipe.get_bind_group_layout(0);
        let make = |view: TonemapView| {
            let buf = gpu.device.create_buffer_init(&BufferInitDescriptor {
                label: Some("d3_tm_view"),
                contents: bytemuck::bytes_of(&view),
                usage: Usages::UNIFORM,
            });
            let entries = [
                Bge {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(hdr),
                },
                Bge {
                    binding: 1,
                    resource: buf.as_entire_binding(),
                },
            ];
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("d3_tm_bg"),
                layout: &layout,
                entries: &entries,
            });
            (view, group)
        };
        self.tonemap_views = wanted.into_iter().map(make).collect();
    }
    pub fn ensure_shadow(&mut self, gpu: &Gpu, res: u32) {
        if self.shadow.as_ref().is_some_and(|s| s.0 == res) {
            return;
        }
        let tex = depth_map(gpu, "d3_shadow", [res; 2]);
        let view = tex.create_view(&Default::default());
        let entries = [
            Bge {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            Bge {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
            },
        ];
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_shadow_bg"),
            layout: &self.shadow_layout,
            entries: &entries,
        });
        self.shadow = Some((res, tex, view, bg));
    }
}

/// A pass that draws shadows into a map, which is empty at first.
pub(super) fn depth_pass<'a>(
    enc: &'a mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    empty: bool,
) -> wgpu::RenderPass<'a> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: match empty {
                    true => wgpu::LoadOp::Clear(1.0),
                    false => wgpu::LoadOp::Load,
                },
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// A texture that shadows are drawn into and read from.
pub(super) fn depth_map(gpu: &Gpu, label: &str, [width, height]: [u32; 2]) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TextureFormat::Depth24Plus,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

pub(super) fn shadow_shader(dev: &wgpu::Device) -> wgpu::ShaderModule {
    dev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("d3_sh_wgsl"),
        source: wgpu::ShaderSource::Wgsl(SHADOW_3D_WGSL.into()),
    })
}

/// The pipeline that draws shapes and terrain into a shadow map.
pub(super) fn shape_shadow_pipe(
    dev: &wgpu::Device,
    layout: &PipelineLayout,
    cull: Option<wgpu::Face>,
) -> wgpu::RenderPipeline {
    let shader = (&shadow_shader(dev), "vs_main");
    make_shadow_pipe_v(dev, layout, shader, vertex_layout_3d(), cull)
}

/// Draws one side of every part into a shadow map, or with no `cull` both.
pub fn make_shadow_pipe_v(
    dev: &wgpu::Device,
    layout: &PipelineLayout,
    (shader, entry): (&wgpu::ShaderModule, &str),
    vb: wgpu::VertexBufferLayout<'static>,
    cull: Option<wgpu::Face>,
) -> wgpu::RenderPipeline {
    let ds = wgpu::DepthStencilState {
        format: TextureFormat::Depth24Plus,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::Less),
        stencil: Default::default(),
        bias: wgpu::DepthBiasState {
            constant: 2,
            slope_scale: 2.0,
            clamp: 0.0,
        },
    };
    let buffers = [Some(vb)];
    dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("d3_shadow"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        fragment: None,
        primitive: wgpu::PrimitiveState {
            cull_mode: cull,
            front_face: wgpu::FrontFace::Ccw,
            ..Default::default()
        },
        depth_stencil: Some(ds),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn make_sky_pipe(
    dev: &wgpu::Device,
    layout: &PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: TextureFormat,
) -> wgpu::RenderPipeline {
    let ds = wgpu::DepthStencilState {
        format: TextureFormat::Depth24Plus,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: Default::default(),
        bias: Default::default(),
    };
    let targets = [Some(format.into())];
    dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("d3_sky"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_sky"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_sky"),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        primitive: Default::default(),
        depth_stencil: Some(ds),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn make_solid_pipeline(
    dev: &wgpu::Device,
    layout: &PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: TextureFormat,
    cull_mode: Option<wgpu::Face>,
    blend: bool,
) -> wgpu::RenderPipeline {
    make_solid_pipeline_v(
        dev,
        layout,
        shader,
        format,
        cull_mode,
        blend,
        vertex_layout_3d(),
    )
}

pub fn make_solid_pipeline_v(
    dev: &wgpu::Device,
    layout: &PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: TextureFormat,
    cull_mode: Option<wgpu::Face>,
    blend: bool,
    vb: wgpu::VertexBufferLayout<'static>,
) -> wgpu::RenderPipeline {
    let shader = (shader, "fs_main");
    make_surface_pipeline(dev, layout, shader, format, cull_mode, blend, vb)
}

/// A pipeline that draws surfaces with the fragment entry point named beside the shader.
pub(super) fn make_surface_pipeline(
    dev: &wgpu::Device,
    layout: &PipelineLayout,
    (shader, fragment): (&wgpu::ShaderModule, &str),
    format: TextureFormat,
    cull_mode: Option<wgpu::Face>,
    blend: bool,
    vb: wgpu::VertexBufferLayout<'static>,
) -> wgpu::RenderPipeline {
    let depth = wgpu::DepthStencilState {
        format: TextureFormat::Depth24Plus,
        depth_write_enabled: Some(!blend),
        depth_compare: Some(wgpu::CompareFunction::Less),
        stencil: Default::default(),
        bias: Default::default(),
    };
    let target = wgpu::ColorTargetState {
        format,
        blend: blend.then_some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    };
    let (buffers, targets) = ([Some(vb)], [Some(target)]);
    dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("d3_solid"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode,
            front_face: wgpu::FrontFace::Ccw,
            ..Default::default()
        },
        depth_stencil: Some(depth),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn make_atlas_layout(dev: &wgpu::Device) -> BindGroupLayout {
    let t = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2Array,
        multisampled: false,
    };
    let s = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    let e = [0, 1].map(|i| wgpu::BindGroupLayoutEntry {
        binding: i,
        visibility: Stages::FRAGMENT,
        count: None,
        ty: if i == 0 { t } else { s },
    });
    dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &e,
    })
}

/// A pipeline for billboards: cut out (0), blended (1), or into the shadow map (2), which does not read it.
pub(super) fn make_bb_pipe(
    dev: &wgpu::Device,
    ls: [&BindGroupLayout; 4],
    sh: &wgpu::ShaderModule,
    format: TextureFormat,
    i: usize,
) -> wgpu::RenderPipeline {
    let has_c = i < 2;
    let (used, vs, fs) = match has_c {
        true => (4, "vs_main", "fs_main"),
        false => (3, "vs_shadow", "fs_shadow"),
    };
    let lay = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &ls.map(Some)[..used],
        immediate_size: 0,
    });
    let mut bias = wgpu::DepthBiasState::default();
    if !has_c {
        (bias.constant, bias.slope_scale) = (2, 2.0);
    }
    let ds = wgpu::DepthStencilState {
        format: TextureFormat::Depth24Plus,
        depth_write_enabled: Some(i != 1),
        depth_compare: Some(wgpu::CompareFunction::Less),
        stencil: Default::default(),
        bias,
    };
    let tgt = [Some(wgpu::ColorTargetState {
        format,
        blend: (i == 1).then_some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&lay),
        vertex: wgpu::VertexState {
            module: sh,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: sh,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: if has_c { &tgt } else { &[] },
        }),
        primitive: Default::default(),
        depth_stencil: Some(ds),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

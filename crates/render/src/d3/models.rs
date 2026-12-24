use crate::gpu::Gpu;
use assets3d::material::MaterialAsset3d;
use assets3d::model::ModelAsset3d;
use assets3d::verts::L3dVertexWords;
use game::d3::Mesh3dId;
use std::collections::{BTreeSet, HashMap};
use std::mem::size_of;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, TextureFormat, TextureView,
};

pub const PBR_TEXTURED_WGSL: &str = include_str!("pbr_textured.wgsl");

const MODEL_VERT_ATTRS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4, 4 => Unorm8x4, 5 => Float32x2,
];

pub fn model_vertex_layout_3d() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<L3dVertexWords>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &MODEL_VERT_ATTRS,
    }
}

pub struct CachedSubmesh3d {
    pub vertex_buffer: Buffer,
    pub index_buffer: Buffer,
    pub edge_buffer: Buffer,
    pub index_count: u32,
    pub edge_count: u32,
    pub material: Option<u16>,
}

pub struct CachedMaterial3d {
    pub mat: MaterialAsset3d,
    pub bind_group: BindGroup,
}

pub struct CachedModel3d {
    pub submeshes: Vec<CachedSubmesh3d>,
    pub materials: Vec<CachedMaterial3d>,
}

pub struct ModelPipelines {
    pub mat_layout: BindGroupLayout,
    pub solid_cull: wgpu::RenderPipeline,
    pub solid_nocull: wgpu::RenderPipeline,
    pub blend_cull: wgpu::RenderPipeline,
    pub blend_nocull: wgpu::RenderPipeline,
    pub shadow_pipe: wgpu::RenderPipeline,
    pub default_white: TextureView,
    pub default_normal: TextureView,
    pub sampler: wgpu::Sampler,
    pub default_mat_group: BindGroup,
}

#[derive(Default)]
pub struct ModelCache3d {
    entries: HashMap<(usize, u16), Option<CachedModel3d>>,
}

pub fn upload_tex_2d(gpu: &Gpu, w: u32, h: u32, rgba: &[u8], fmt: TextureFormat) -> TextureView {
    let size = wgpu::Extent3d {
        width: w.max(1),
        height: h.max(1),
        depth_or_array_layers: 1,
    };
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("d3_model_tex"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: fmt,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(4 * w.max(1)),
        rows_per_image: Some(h.max(1)),
    };
    gpu.queue
        .write_texture(tex.as_image_copy(), rgba, layout, size);
    tex.create_view(&Default::default())
}

pub fn make_mat_group(
    dev: &wgpu::Device,
    layout: &BindGroupLayout,
    vs: [&TextureView; 5],
    samp: &wgpu::Sampler,
) -> BindGroup {
    use wgpu::BindingResource::{Sampler, TextureView as Tv};
    let entries = [
        Bge {
            binding: 0,
            resource: Tv(vs[0]),
        },
        Bge {
            binding: 1,
            resource: Tv(vs[1]),
        },
        Bge {
            binding: 2,
            resource: Tv(vs[2]),
        },
        Bge {
            binding: 3,
            resource: Tv(vs[3]),
        },
        Bge {
            binding: 4,
            resource: Tv(vs[4]),
        },
        Bge {
            binding: 5,
            resource: Sampler(samp),
        },
    ];
    dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("d3_model_mat"),
        layout,
        entries: &entries,
    })
}

impl ModelPipelines {
    pub fn new(r: &super::Renderer3d, gpu: &Gpu) -> Self {
        let dev = &gpu.device;
        let tex_ty = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let tex = |b| wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: Stages::FRAGMENT,
            count: None,
            ty: tex_ty,
        };
        let samp = wgpu::BindGroupLayoutEntry {
            binding: 5,
            visibility: Stages::FRAGMENT,
            count: None,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        };
        let mat_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_model_mat_layout"),
            entries: &[tex(0), tex(1), tex(2), tex(3), tex(4), samp],
        });
        let bgls = [
            Some(&r.frame_layout),
            Some(&r.draw_layout),
            Some(&r.shadow_layout),
            Some(&mat_layout),
        ];
        let pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("d3_model_pl"),
            bind_group_layouts: &bgls,
            immediate_size: 0,
        });
        let sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_pbr_textured"),
            source: wgpu::ShaderSource::Wgsl(PBR_TEXTURED_WGSL.into()),
        });
        let sh_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_model_shadow_wgsl"),
            source: wgpu::ShaderSource::Wgsl(super::SHADOW_3D_WGSL.into()),
        });
        let vl = model_vertex_layout_3d();
        let mk = |c, b| super::make_solid_pipeline_v(dev, &pl, &sh, r.hdr_format, c, b, vl.clone());
        let default_white = upload_tex_2d(gpu, 1, 1, &[255; 4], TextureFormat::Rgba8Unorm);
        let default_normal =
            upload_tex_2d(gpu, 1, 1, &[128, 128, 255, 255], TextureFormat::Rgba8Unorm);
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("d3_model_samp"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let default_mat_group = make_mat_group(dev, &mat_layout, [&default_white; 5], &sampler);
        Self {
            mat_layout,
            solid_cull: mk(Some(wgpu::Face::Back), false),
            solid_nocull: mk(None, false),
            blend_cull: mk(Some(wgpu::Face::Back), true),
            blend_nocull: mk(None, true),
            shadow_pipe: super::make_shadow_pipe_v(dev, &r.pipeline_layout, &sh_sh, vl),
            default_white,
            default_normal,
            sampler,
            default_mat_group,
        }
    }
}

impl ModelCache3d {
    pub fn len(&self) -> usize {
        self.entries.values().filter(|v| v.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn ensure(
        &mut self,
        gpu: &Gpu,
        pipes: &ModelPipelines,
        id: Mesh3dId,
    ) -> Option<&CachedModel3d> {
        let key = (id.pack.blobs.as_ptr() as usize, id.index);
        self.entries
            .entry(key)
            .or_insert_with(|| {
                id.pack
                    .blobs
                    .get(usize::from(id.index))
                    .and_then(|b| ModelAsset3d::decode_l3d(b).ok())
                    .map(|m| upload_model(gpu, pipes, &m))
            })
            .as_ref()
    }
}

fn gpu_buf(dev: &wgpu::Device, contents: &[u8], usage: Usages) -> Buffer {
    dev.create_buffer_init(&BufferInitDescriptor {
        label: Some("d3_model"),
        contents,
        usage,
    })
}

fn upload_model(gpu: &Gpu, pipes: &ModelPipelines, m: &ModelAsset3d) -> CachedModel3d {
    let dev = &gpu.device;
    let mut tex_views: HashMap<(u32, bool), TextureView> = HashMap::new();
    let mut tex_for = |idx: Option<u32>, srgb: bool| -> Option<TextureView> {
        let i = idx?;
        if let Some(v) = tex_views.get(&(i, srgb)) {
            return Some(v.clone());
        }
        let t = m.textures.get(i as usize)?;
        let fmt = if srgb {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        };
        let v = upload_tex_2d(gpu, t.width, t.height, &t.rgba, fmt);
        tex_views.insert((i, srgb), v.clone());
        Some(v)
    };
    let materials = m
        .materials
        .iter()
        .map(|mat| {
            let bc =
                tex_for(mat.base_color_tex, true).unwrap_or_else(|| pipes.default_white.clone());
            let nm = tex_for(mat.normal_tex, false).unwrap_or_else(|| pipes.default_normal.clone());
            let mr = tex_for(mat.metallic_roughness_tex, false)
                .unwrap_or_else(|| pipes.default_white.clone());
            let ao =
                tex_for(mat.occlusion_tex, false).unwrap_or_else(|| pipes.default_white.clone());
            let em = tex_for(mat.emissive_tex, true).unwrap_or_else(|| pipes.default_white.clone());
            let bind_group = make_mat_group(
                dev,
                &pipes.mat_layout,
                [&bc, &nm, &mr, &ao, &em],
                &pipes.sampler,
            );
            CachedMaterial3d {
                mat: mat.clone(),
                bind_group,
            }
        })
        .collect();
    let submeshes = m
        .submeshes
        .iter()
        .map(|sm| {
            let mut edges = BTreeSet::new();
            for t in sm.indices.chunks_exact(3) {
                for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
                    edges.insert([a.min(b), a.max(b)]);
                }
            }
            let edge_idx: Vec<u32> = edges.into_iter().flat_map(|e| e.into_iter()).collect();
            CachedSubmesh3d {
                vertex_buffer: gpu_buf(dev, bytemuck::cast_slice(&sm.vertices), Usages::VERTEX),
                index_buffer: gpu_buf(dev, bytemuck::cast_slice(&sm.indices), Usages::INDEX),
                edge_buffer: gpu_buf(dev, bytemuck::cast_slice(&edge_idx), Usages::INDEX),
                index_count: sm.indices.len() as u32,
                edge_count: edge_idx.len() as u32,
                material: sm.material,
            }
        })
        .collect();
    CachedModel3d {
        submeshes,
        materials,
    }
}

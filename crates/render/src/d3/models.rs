use crate::gpu::Gpu;
use assets3d::verts::L3dVertexWords;
use std::mem::size_of;
use wgpu::{BindGroup, BindGroupEntry as Bge, BindGroupLayout, TextureFormat, TextureView};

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

//! The light pass: below full daylight, a frame's world lights are added over its ambient level into an offscreen
//! light buffer the size of the target, which then multiplies the world drawn so far, before any screen item.

use crate::frame::{Frame, LightInstance};
use crate::gpu::Gpu;
use crate::pipeline::{Instances, make_pipeline};

const LIGHT_BYTES: u64 = std::mem::size_of::<LightInstance>() as u64;

pub(crate) struct Lighting {
    lights: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    instances: Instances,
    /// The light buffer's format: half floats keep the smooth falloff free of banding and let lights add past 1
    /// before the composite caps them; `Rgba8Unorm` on a device that cannot render to them (`effect_format`).
    format: wgpu::TextureFormat,
    /// The light buffer, its size and the composite's bind group on it, kept until the target size changes.
    buffer: Option<([u32; 2], wgpu::TextureView, wgpu::BindGroup)>,
}

impl Lighting {
    /// `world` is the sprite pipelines' layout, whose world bind group carries the camera and palette; `format` is
    /// the light buffer's.
    pub(crate) fn new(
        device: &wgpu::Device,
        world: &wgpu::PipelineLayout,
        [target_format, format]: [wgpu::TextureFormat; 2],
    ) -> Lighting {
        use wgpu::BlendFactor::{Dst, One, Zero};
        let factors = |src_factor, dst_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor,
            operation: wgpu::BlendOperation::Add,
        };
        let add = factors(One, One);
        let target = |format, color, alpha| wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState { color, alpha }),
            write_mask: wgpu::ColorWrites::ALL,
        };
        let lights = make_pipeline(
            device,
            world,
            &device.create_shader_module(wgpu::include_wgsl!("shaders/light.wgsl")),
            LIGHT_BYTES,
            &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32, 2 => Uint32],
            target(format, add, add),
        );
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("light buffer"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let composite_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // The result is the source (the light) times what is already drawn; the target's alpha is kept.
        let (multiply, keep) = (factors(Dst, Zero), factors(Zero, One));
        let composite = make_pipeline(
            device,
            &composite_layout,
            &device.create_shader_module(wgpu::include_wgsl!("shaders/light_composite.wgsl")),
            0,
            &[],
            target(target_format, multiply, keep),
        );
        Lighting {
            lights,
            composite,
            layout,
            instances: Instances::new(device, LIGHT_BYTES),
            format,
            buffer: None,
        }
    }

    /// Records the light buffer pass and the multiply over `rect` (`[x, y, w, h]`) of `target`, a target of `size`
    /// pixels whose world items are already drawn through a viewport of `rect`. `world` is the world bind group
    /// (camera and palette, already written for this frame).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: [u32; 2],
        rect: [u32; 4],
        frame: &Frame,
        world: &wgpu::BindGroup,
    ) {
        if self.buffer.as_ref().is_none_or(|b| b.0 != size) {
            self.buffer = Some(self.make_buffer(&gpu.device, size));
        }
        let Some((_, view, group)) = &self.buffer else {
            return;
        };
        self.instances
            .upload(gpu, bytemuck::cast_slice(&frame.lights));
        let a = f64::from(frame.ambient) / 255.0;
        let clear = wgpu::Color {
            r: a,
            g: a,
            b: a,
            a: 1.0,
        };
        let [x, y, w, h] = rect;
        {
            let mut pass = begin(encoder, view, wgpu::LoadOp::Clear(clear), "lights");
            pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, w, h);
            if !frame.lights.is_empty() {
                pass.set_pipeline(&self.lights);
                pass.set_bind_group(0, world, &[]);
                pass.set_vertex_buffer(0, self.instances.buffer.slice(..));
                pass.draw(0..6, 0..frame.lights.len() as u32);
            }
        }
        let mut pass = begin(encoder, target, wgpu::LoadOp::Load, "light composite");
        pass.set_scissor_rect(x, y, w, h);
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn make_buffer(
        &self,
        device: &wgpu::Device,
        size: [u32; 2],
    ) -> ([u32; 2], wgpu::TextureView, wgpu::BindGroup) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("light buffer"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        (size, view, group)
    }
}

/// Begins a render pass on `view` with `load`, storing the result.
pub(crate) fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    label: &str,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

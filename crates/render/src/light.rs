//! The light pass: below full daylight, a frame's world lights are added over its ambient level into an offscreen
//! light buffer the size of the target, which then multiplies the world drawn so far, before any screen item.

use crate::frame::{Frame, LightInstance, MAX_SHADOW_LIGHTS, SHADOW_LIGHT_BIT};
use crate::gpu::Gpu;
use crate::normals::{NormalPass, NormalSources};
use crate::pipeline::{
    COLOR_WORD_BYTES, Instances, color_word_attribute, color_word_layout, make_pipeline_buffers,
    make_pipeline_entries, make_pipeline_stepped, padded_words,
};
use crate::shadow::{SHADOW_VERTEX_BYTES, build_shadow_volume};
use game::render::AmbientScale;
use std::ops::Range;

const LIGHT_BYTES: u64 = std::mem::size_of::<LightInstance>() as u64;
const MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// The normal buffer's format (CL contract rule 13): normals in `r` and `g`, `mapped` in `b`, coverage in `a`.
pub(crate) const NORMAL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The normal buffer's flat clear: a zero normal is stored as byte 128 on each axis, unmapped and uncovered.
const FLAT_NORMAL: wgpu::Color = wgpu::Color {
    r: 128.0 / 255.0,
    g: 128.0 / 255.0,
    b: 0.0,
    a: 0.0,
};

/// The linear light an ambient `level` gives under `scale`, 0 to 1: the light pass clears its buffer to this.
pub fn ambient_linear(level: u8, scale: AmbientScale) -> f64 {
    let s = f64::from(level) / 255.0;
    match scale {
        AmbientScale::Linear => s,
        AmbientScale::Perceptual if s <= 0.04045 => s / 12.92,
        AmbientScale::Perceptual => ((s + 0.055) / 1.055).powf(2.4),
    }
}

pub(crate) struct Lighting {
    lights: wgpu::RenderPipeline,
    shadow_mask: wgpu::RenderPipeline,
    shadowed_lights: wgpu::RenderPipeline,
    /// The plain and shadowed lights over normal-mapped items (rule 15), used only when the normal pass ran.
    shaded: [wgpu::RenderPipeline; 2],
    /// The shaded lights' third bind group (the normal buffer and the light height), and an empty second one for
    /// the plain shaded lights, which read no shadow mask.
    normal_layout: wgpu::BindGroupLayout,
    no_mask: wgpu::BindGroup,
    composite: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    instances: Instances,
    /// The lights' colour words (`Frame::light_colors`), in the order `instances` holds the lights, vertex slot 1.
    colors: Instances,
    shadow_verts: Instances,
    /// The light buffer's format: half floats keep the smooth falloff free of banding and let lights add past 1
    /// before the composite caps them; `Rgba8Unorm` on a device that cannot render to them (`effect_format`).
    format: wgpu::TextureFormat,
    /// The light buffer, its size and the composite's bind group on it, kept until the target size changes.
    buffer: Option<([u32; 2], wgpu::TextureView, wgpu::BindGroup)>,
    /// The per-light shadow mask texture (`R8Unorm`), allocated lazily only when shadow-casting lights draw.
    mask: Option<([u32; 2], wgpu::TextureView, wgpu::BindGroup)>,
    /// The normal buffer (CL contract rule 13), the light buffer's size, allocated when first recorded.
    normals: Option<([u32; 2], wgpu::Texture, wgpu::TextureView, wgpu::BindGroup)>,
    /// The light shaders' own uniform beside the normal buffer (decision 8): the frame's light height.
    height: wgpu::Buffer,
    /// Record the normal buffer even when no normal pass is needed (`Capturer::capture_normals`).
    pub(crate) keep_normals: bool,
    /// Whether the last light pass recorded the normal buffer.
    normals_recorded: bool,
    /// The pass that draws the world's normals into the normal buffer.
    normal_pass: NormalPass,
}

impl Lighting {
    /// `world` is the sprite pipelines' layout, whose world bind group carries the camera and palette; `format` is
    /// the light buffer's.
    pub(crate) fn new(
        device: &wgpu::Device,
        world: &wgpu::PipelineLayout,
        [world_layout, target_layout]: [&wgpu::BindGroupLayout; 2],
        [target_format, format]: [wgpu::TextureFormat; 2],
    ) -> Lighting {
        use wgpu::BlendFactor::{Dst, One, Zero};
        let factors = |src_factor, dst_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor,
            operation: wgpu::BlendOperation::Add,
        };
        let add = factors(One, One);
        let max = wgpu::BlendComponent {
            operation: wgpu::BlendOperation::Max,
            ..add
        };
        let target = |format, color, alpha| wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState { color, alpha }),
            write_mask: wgpu::ColorWrites::ALL,
        };
        let attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32, 2 => Uint32];
        let color_attr = color_word_attribute(3);
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: LIGHT_BYTES,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attrs,
            }),
            Some(color_word_layout(&color_attr)),
        ];
        let lights = make_pipeline_buffers(
            device,
            world,
            &device.create_shader_module(wgpu::include_wgsl!("shaders/light.wgsl")),
            &buffers,
            target(format, add, add),
        );
        let shadow_mask = make_pipeline_stepped(
            device,
            world,
            &device.create_shader_module(wgpu::include_wgsl!("shaders/shadow_mask.wgsl")),
            (SHADOW_VERTEX_BYTES, wgpu::VertexStepMode::Vertex),
            &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
            target(MASK_FORMAT, max, max),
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
        let shadowed_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(world_layout), Some(&layout)],
            immediate_size: 0,
        });
        let shadowed_lights = make_pipeline_buffers(
            device,
            &shadowed_layout,
            &device.create_shader_module(wgpu::include_wgsl!("shaders/light_shadowed.wgsl")),
            &buffers,
            target(format, add, add),
        );
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let height_entry = wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let normal_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("normal buffer"),
            entries: &[texture(0), height_entry],
        });
        let empty = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("no shadow mask"),
            entries: &[],
        });
        let no_mask = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &empty,
            entries: &[],
        });
        let shaded_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shaded lights"),
            source: wgpu::ShaderSource::Wgsl(crate::normals::LIGHT_NORMAL_WGSL.into()),
        });
        let shaded = [(&empty, "fs"), (&layout, "fs_shadowed")].map(|(second, fs)| {
            let groups = [Some(world_layout), Some(second), Some(&normal_layout)];
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &groups,
                immediate_size: 0,
            });
            let state = target(format, add, add);
            make_pipeline_entries(
                device,
                &pipeline_layout,
                &shaded_module,
                &buffers,
                state,
                ["vs", fs],
            )
        });
        let composite_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // The result is the source (the light) times what is already drawn; the target's alpha is kept.
        let (multiply, keep) = (factors(Dst, Zero), factors(Zero, One));
        let composite = crate::pipeline::make_pipeline(
            device,
            &composite_layout,
            &device.create_shader_module(wgpu::include_wgsl!("shaders/light_composite.wgsl")),
            0,
            &[],
            target(target_format, multiply, keep),
        );
        Lighting {
            lights,
            shadow_mask,
            shadowed_lights,
            shaded,
            normal_layout,
            no_mask,
            composite,
            layout,
            instances: Instances::new(device, LIGHT_BYTES),
            colors: Instances::new(device, COLOR_WORD_BYTES),
            shadow_verts: Instances::new(device, SHADOW_VERTEX_BYTES),
            format,
            buffer: None,
            mask: None,
            normals: None,
            height: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("light height"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            keep_normals: false,
            normals_recorded: false,
            normal_pass: NormalPass::new(device, world_layout, target_layout),
        }
    }

    /// Records the normal buffer for `frame` at `size`: cleared flat, then, when `draw`, the normal pass over its
    /// world items within `rect`, with the frame's light height written to the light shaders' uniform.
    fn record_normals(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        (size, rect): ([u32; 2], [u32; 4]),
        frame: &Frame,
        sources: Option<&NormalSources>,
    ) {
        let height = [frame.light_height, 0.0, 0.0, 0.0];
        gpu.queue
            .write_buffer(&self.height, 0, bytemuck::cast_slice(&height));
        self.normal_buffer(&gpu.device, size);
        let view = &self.normals.as_ref().expect("made above").2;
        let mut pass = begin_in(
            encoder,
            view,
            wgpu::LoadOp::Clear(FLAT_NORMAL),
            rect,
            "normals",
        );
        if let Some(sources) = sources {
            self.normal_pass.record(gpu, &mut pass, frame, sources);
        }
        self.normals_recorded = true;
    }

    /// The normal buffer at `size`, made (or remade at a new size) when needed.
    fn normal_buffer(
        &mut self,
        device: &wgpu::Device,
        size: [u32; 2],
    ) -> &([u32; 2], wgpu::Texture, wgpu::TextureView, wgpu::BindGroup) {
        if self.normals.as_ref().is_none_or(|n| n.0 != size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("normal buffer"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: NORMAL_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.normal_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.height.as_entire_binding(),
                    },
                ],
            });
            self.normals = Some((size, texture, view, group));
        }
        self.normals.as_ref().expect("made above")
    }

    /// The normal buffer the last frame drew at `size`, for reading back; when that frame's light pass did not
    /// record one (full daylight, or no normal pass), it is recorded flat into `encoder` first.
    pub(crate) fn normals_for_capture(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 2],
    ) -> &wgpu::Texture {
        let recorded = self.normals_recorded && self.normals.as_ref().is_some_and(|n| n.0 == size);
        if !recorded {
            let (_, _, view, _) = self.normal_buffer(&gpu.device, size);
            begin(encoder, view, wgpu::LoadOp::Clear(FLAT_NORMAL), "normals");
        }
        &self.normals.as_ref().expect("made above").1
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
        (world, sources): (&wgpu::BindGroup, &NormalSources),
        soft: bool,
    ) {
        if self.buffer.as_ref().is_none_or(|b| b.0 != size) {
            self.buffer = Some(self.make_buffer(&gpu.device, size, self.format, "light buffer"));
        }
        self.normals_recorded = false;
        // The normal pass runs only for a frame with lights and a normal-mapped world sprite (decision 6).
        let mapped = NormalPass::needed(frame) && (self.keep_normals || !frame.lights.is_empty());
        if mapped || self.keep_normals {
            let sources = mapped.then_some(sources);
            self.record_normals(gpu, encoder, (size, rect), frame, sources);
        }
        let has_shadows = !frame.occluders.is_empty()
            && !frame.occluders_overflowed
            && frame
                .lights
                .iter()
                .any(|l| l.packed & SHADOW_LIGHT_BIT != 0);
        let mut ranges: Vec<Range<u32>> = Vec::new();
        // Every light's colour word, zero-padded, uploaded whenever lights draw (CL contract decision 3).
        let words = padded_words(&frame.light_colors, frame.lights.len());
        let plain_count = if !has_shadows {
            self.instances
                .upload(gpu, bytemuck::cast_slice(&frame.lights));
            self.colors.upload(gpu, bytemuck::cast_slice(&words));
            frame.lights.len() as u32
        } else {
            let (mut plain, mut shadowed, mut verts) = (Vec::new(), Vec::new(), Vec::new());
            let (mut plain_words, mut shadowed_words) = (Vec::new(), Vec::new());
            let mut budget = 0usize;
            for (&light, &word) in frame.lights.iter().zip(&words) {
                if light.packed & SHADOW_LIGHT_BIT != 0 && budget < MAX_SHADOW_LIGHTS {
                    let start = verts.len() as u32;
                    build_shadow_volume(
                        light.pos,
                        light.radius,
                        &frame.occluders,
                        soft,
                        &mut verts,
                    );
                    if verts.len() as u32 > start {
                        // Only a light with an edge in reach uses a shadow slot.
                        budget += 1;
                        shadowed.push(light);
                        shadowed_words.push(word);
                        ranges.push(start..verts.len() as u32);
                        continue;
                    }
                }
                plain.push(light);
                plain_words.push(word);
            }
            let count = plain.len() as u32;
            plain.extend_from_slice(&shadowed);
            plain_words.extend_from_slice(&shadowed_words);
            self.instances.upload(gpu, bytemuck::cast_slice(&plain));
            self.colors.upload(gpu, bytemuck::cast_slice(&plain_words));
            self.shadow_verts.upload(gpu, bytemuck::cast_slice(&verts));
            count
        };
        if !ranges.is_empty() && self.mask.as_ref().is_none_or(|m| m.0 != size) {
            self.mask = Some(self.make_buffer(&gpu.device, size, MASK_FORMAT, "shadow mask"));
        }
        let Some((_, view, group)) = &self.buffer else {
            return;
        };
        // Lights shade normal-mapped items only when the normal pass drew this frame (decision 6).
        let shading = self.normals.as_ref().map(|n| &n.3).filter(|_| mapped);
        let a = ambient_linear(frame.ambient, frame.ambient_scale);
        let clear = wgpu::Color {
            r: a,
            g: a,
            b: a,
            a: 1.0,
        };
        let [x, y, w, h] = rect;
        {
            let mut pass = begin_in(encoder, view, wgpu::LoadOp::Clear(clear), rect, "lights");
            if plain_count > 0 {
                pass.set_pipeline(&self.lights);
                pass.set_bind_group(0, world, &[]);
                if let Some(normals) = shading {
                    pass.set_pipeline(&self.shaded[0]);
                    pass.set_bind_group(1, &self.no_mask, &[]);
                    pass.set_bind_group(2, normals, &[]);
                }
                pass.set_vertex_buffer(0, self.instances.buffer.slice(..));
                pass.set_vertex_buffer(1, self.colors.buffer.slice(..));
                pass.draw(0..6, 0..plain_count);
            }
        }
        if let Some((_, mask_view, mask_group)) = &self.mask {
            for (i, range) in ranges.into_iter().enumerate() {
                let inst = plain_count + i as u32;
                let clear_mask = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
                {
                    let mut pass = begin_in(encoder, mask_view, clear_mask, rect, "shadow mask");
                    pass.set_pipeline(&self.shadow_mask);
                    pass.set_bind_group(0, world, &[]);
                    pass.set_vertex_buffer(0, self.shadow_verts.buffer.slice(..));
                    pass.draw(range, 0..1);
                }
                let mut pass = begin_in(encoder, view, wgpu::LoadOp::Load, rect, "light shadowed");
                pass.set_pipeline(&self.shadowed_lights);
                pass.set_bind_group(0, world, &[]);
                pass.set_bind_group(1, mask_group, &[]);
                if let Some(normals) = shading {
                    pass.set_pipeline(&self.shaded[1]);
                    pass.set_bind_group(2, normals, &[]);
                }
                pass.set_vertex_buffer(0, self.instances.buffer.slice(..));
                pass.set_vertex_buffer(1, self.colors.buffer.slice(..));
                pass.draw(0..6, inst..inst + 1);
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
        format: wgpu::TextureFormat,
        label: &str,
    ) -> ([u32; 2], wgpu::TextureView, wgpu::BindGroup) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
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

/// Begins a render pass on `view` with viewport and scissor set to `rect`.
fn begin_in<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    [x, y, w, h]: [u32; 4],
    label: &str,
) -> wgpu::RenderPass<'a> {
    let mut pass = begin(encoder, view, load, label);
    pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
    pass.set_scissor_rect(x, y, w, h);
    pass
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

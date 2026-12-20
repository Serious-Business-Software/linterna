//! Normal maps (CL contract decision 4 and rules 12 to 14): which images of an atlas have one, cached per atlas, and
//! the normal pass, which draws the world's normals into the light pass's normal buffer.

use crate::frame::AtlasInstance;
use crate::frame::{Batch, Family, Frame, Pipe};
use crate::gpu::Gpu;
use crate::pipeline::{COLOR_WORD_BYTES, Instances};
use game::{Atlas, BlendMode, Space, SpriteId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The normal pass for atlas sprites, glyphs and fills (rules 13 and 14): entry points `vs` (`Sprite`,
/// `SpriteRect`, glyphs and fills), `vs_transformed` (`SpriteEx`) and `fs`.
pub const NORMAL_ATLAS_WGSL: &str = include_str!("shaders/normal_atlas.wgsl");

/// The images of one atlas that have a normal map, by name, each with its normal map (`Atlas::normal_of`).
pub(crate) type NormalTable = Arc<HashMap<&'static str, SpriteId>>;

/// The normal maps of `atlas`, worked out once per atlas (rule 12: the renderer caches the mapping).
pub(crate) fn normal_table(atlas: &'static Atlas) -> NormalTable {
    static TABLES: Mutex<Vec<(usize, NormalTable)>> = Mutex::new(Vec::new());
    // Atlases are `'static`, so an address names one atlas for the life of the process.
    let key = std::ptr::from_ref(atlas) as usize;
    let mut tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, table)) = tables.iter().find(|(k, _)| *k == key) {
        return table.clone();
    }
    let table: HashMap<&'static str, SpriteId> = atlas
        .sprites
        .iter()
        .filter_map(|s| s.name.strip_suffix("#normal"))
        .filter_map(|name| {
            let sprite = atlas.sprite(name)?;
            Some((sprite.name(), atlas.normal_of(sprite)?))
        })
        .collect();
    let table = Arc::new(table);
    tables.push((key, table.clone()));
    table
}

const ENTRY_BYTES: u64 = 16;

/// What the normal pass draws from, all owned by the sprite renderer: the world bind group on the atlas pages, the
/// atlas instances and their colour words, and the number of layers in the pages (glyph pages last).
pub(crate) struct NormalSources<'a> {
    pub(crate) world: &'a wgpu::BindGroup,
    pub(crate) sprites: &'a wgpu::Buffer,
    pub(crate) colors: &'a wgpu::Buffer,
    pub(crate) layers: u32,
}

/// The normal pass's pipelines (rule 13), over the sprite pipelines' world bind group and a uniform of its own.
pub(crate) struct NormalPass {
    atlas: wgpu::RenderPipeline,
    transformed: wgpu::RenderPipeline,
    /// `Frame::sprite_normals`, zero-padded to the sprite count, vertex slot 2.
    entries: Instances,
    layers: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl NormalPass {
    pub(crate) fn new(device: &wgpu::Device, world: &wgpu::BindGroupLayout) -> NormalPass {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("normal pass"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let layers = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("normal pass layers"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: layers.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(world), Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("normal pass"),
            source: wgpu::ShaderSource::Wgsl(NORMAL_ATLAS_WGSL.into()),
        });
        let instance = wgpu::VertexStepMode::Instance;
        let sprite =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint32x2, 3 => Uint32];
        let (color, entry) = (
            wgpu::vertex_attr_array![4 => Uint32],
            wgpu::vertex_attr_array![5 => Uint32x4],
        );
        let sprite_bytes = std::mem::size_of::<AtlasInstance>() as u64;
        let buffers = [
            (sprite_bytes, &sprite[..]),
            (COLOR_WORD_BYTES, &color),
            (ENTRY_BYTES, &entry),
        ]
        .map(|(array_stride, attributes)| {
            Some(wgpu::VertexBufferLayout {
                array_stride,
                step_mode: instance,
                attributes,
            })
        });
        // Normals blend over by coverage; coverage itself blends as premultiplied alpha (rule 13).
        let blend = |src_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let target = Some(wgpu::ColorTargetState {
            format: crate::light::NORMAL_FORMAT,
            blend: Some(wgpu::BlendState {
                color: blend(wgpu::BlendFactor::SrcAlpha),
                alpha: blend(wgpu::BlendFactor::One),
            }),
            write_mask: wgpu::ColorWrites::ALL,
        });
        let pipeline = |entry_point| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("normal pass"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: std::slice::from_ref(&target),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        NormalPass {
            atlas: pipeline("vs"),
            transformed: pipeline("vs_transformed"),
            entries: Instances::new(device, ENTRY_BYTES),
            layers,
            group,
        }
    }

    /// Whether `frame` has a world sprite with a normal map (decision 6); only world sprites have entries.
    pub(crate) fn needed(frame: &Frame) -> bool {
        frame.sprite_normals.iter().any(|e| e[3] != 0)
    }

    /// Draws the world items of `frame` that the colour pass blends with `Alpha` into `pass`, the normal buffer
    /// already cleared flat, in order; items drawn with `Add`, `Multiply` or `Screen` write nothing.
    pub(crate) fn record(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &Frame,
        sources: &NormalSources,
    ) {
        let mut all = frame.sprite_normals.clone();
        all.resize(frame.sprites.len(), [0; 4]);
        self.entries.upload(gpu, bytemuck::cast_slice(&all));
        let layers = [sources.layers, 0, 0, 0];
        gpu.queue
            .write_buffer(&self.layers, 0, bytemuck::cast_slice(&layers));
        pass.set_bind_group(0, sources.world, &[]);
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_vertex_buffer(0, sources.sprites.slice(..));
        pass.set_vertex_buffer(1, sources.colors.slice(..));
        pass.set_vertex_buffer(2, self.entries.buffer.slice(..));
        for (n, Batch { space, pipe, range }) in frame.batches.iter().enumerate() {
            if *space != Space::World {
                break;
            }
            if frame.blend(n) != BlendMode::Alpha {
                continue;
            }
            let family = match *pipe {
                Pipe::Material { family, .. } => Some(family),
                Pipe::Atlas => Some(Family::Atlas),
                Pipe::TransformedAtlas => Some(Family::TransformedAtlas),
                _ => None,
            };
            let pipeline = match family {
                Some(Family::Atlas | Family::Fill) => &self.atlas,
                Some(Family::TransformedAtlas) => &self.transformed,
                _ => continue,
            };
            pass.set_pipeline(pipeline);
            pass.draw(0..6, range.clone());
        }
    }
}

//! Normal maps (CL contract decision 4 and rules 12 to 14): which images of an atlas have one, cached per atlas, and
//! the normal pass, which draws the world's normals into the light pass's normal buffer.

use crate::frame::{AtlasInstance, Batch, Frame, Pipe, TargetInstance};
use crate::gpu::Gpu;
use crate::instance::SpriteInstance;
use crate::mesh::MeshVertex;
use crate::mesh_textured::TexturedVertex;
use crate::pipeline::{COLOR_WORD_BYTES, Instances, make_pipeline_stepped};
use game::render::TargetId;
use game::{Atlas, BlendMode, Space, SpriteId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The normal pass for atlas sprites, glyphs and fills (rules 13 and 14): entry points `vs` (`Sprite`,
/// `SpriteRect`, glyphs and fills), `vs_transformed` (`SpriteEx`) and `fs`.
pub const NORMAL_ATLAS_WGSL: &str = include_str!("shaders/normal_atlas.wgsl");

/// The plain and shadowed lights over normal-mapped items (rule 15): entry points `vs`, `fs` and `fs_shadowed`.
pub const LIGHT_NORMAL_WGSL: &str = include_str!("shaders/light_normal.wgsl");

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

/// What the normal pass draws from, all owned by the sprite renderer: the world bind groups on the atlas pages and
/// on the shape texture, the atlas instances and their colour words, the number of layers in the pages (glyph pages
/// last), the shape, target, mesh and textured mesh buffers, and each target's bind group.
pub(crate) struct NormalSources<'a> {
    pub(crate) world: &'a wgpu::BindGroup,
    pub(crate) shape_world: &'a wgpu::BindGroup,
    pub(crate) sprites: &'a wgpu::Buffer,
    pub(crate) colors: &'a wgpu::Buffer,
    pub(crate) layers: u32,
    pub(crate) shapes: &'a wgpu::Buffer,
    pub(crate) targets: &'a wgpu::Buffer,
    pub(crate) meshes: &'a wgpu::Buffer,
    pub(crate) textured: &'a wgpu::Buffer,
    pub(crate) target_groups: &'a [(TargetId, wgpu::BindGroup)],
}

/// The flat writers (rule 14): every other world item drawn into the normal buffer by its own colour shader, whose
/// fragment stage keeps only the alpha it would draw with (its coverage) and writes the flat normal over it.
struct Flat {
    shapes: wgpu::RenderPipeline,
    transformed_shapes: wgpu::RenderPipeline,
    targets: wgpu::RenderPipeline,
    mesh: wgpu::RenderPipeline,
    textured: wgpu::RenderPipeline,
}

/// The colour shader `source` with its fragment stage renamed `colour_of` and a new `fs` that writes a flat normal,
/// mapped 0, premultiplied by the colour stage's alpha.
fn flat_source(source: &str) -> wgpu::ShaderModuleDescriptor<'static> {
    let renamed = source.replace(
        "@fragment\nfn fs(i: VOut) -> @location(0) vec4<f32>",
        "fn colour_of(i: VOut) -> vec4<f32>",
    );
    assert_ne!(renamed, source, "a colour shader without `fs`");
    let fs = "@fragment\nfn fs(i: VOut) -> @location(0) vec4<f32> {\n    let a = colour_of(i).a;\n    \
              return vec4(128.0 / 255.0 * a, 128.0 / 255.0 * a, 0.0, a);\n}\n";
    wgpu::ShaderModuleDescriptor {
        label: Some("flat normals"),
        source: wgpu::ShaderSource::Wgsl(format!("{renamed}\n{fs}").into()),
    }
}

impl Flat {
    fn new(
        device: &wgpu::Device,
        world: &wgpu::BindGroupLayout,
        target: &wgpu::BindGroupLayout,
    ) -> Flat {
        use wgpu::BlendFactor::{One, OneMinusSrcAlpha};
        let component = |src_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor: OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let state = wgpu::ColorTargetState {
            format: crate::light::NORMAL_FORMAT,
            blend: Some(wgpu::BlendState {
                color: component(One),
                alpha: component(One),
            }),
            write_mask: wgpu::ColorWrites::ALL,
        };
        let layout = |groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let (plain, targeted) = (layout(&[Some(world)]), layout(&[Some(world), Some(target)]));
        let make = |layout, source, stride: usize, step, attributes: &[wgpu::VertexAttribute]| {
            let module = device.create_shader_module(flat_source(source));
            let step = (stride as u64, step);
            make_pipeline_stepped(device, layout, &module, step, attributes, state.clone())
        };
        let (instance, vertex) = (wgpu::VertexStepMode::Instance, wgpu::VertexStepMode::Vertex);
        let quad = wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32, 2 => Uint32];
        let shape_bytes = std::mem::size_of::<SpriteInstance>();
        Flat {
            shapes: make(
                &plain,
                include_str!("shaders/sprite.wgsl"),
                shape_bytes,
                instance,
                &quad,
            ),
            transformed_shapes: make(
                &plain,
                include_str!("shaders/shape_transform.wgsl"),
                shape_bytes,
                instance,
                &quad,
            ),
            targets: make(
                &targeted,
                include_str!("shaders/target.wgsl"),
                std::mem::size_of::<TargetInstance>(),
                instance,
                &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Uint32, 4 => Uint32],
            ),
            mesh: make(
                &plain,
                include_str!("shaders/mesh.wgsl"),
                std::mem::size_of::<MeshVertex>(),
                vertex,
                &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32],
            ),
            textured: make(
                &plain,
                include_str!("shaders/mesh_textured.wgsl"),
                std::mem::size_of::<TexturedVertex>(),
                vertex,
                &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint32, 3 => Uint32],
            ),
        }
    }
}

/// The normal pass's pipelines (rule 13), over the sprite pipelines' world bind group and a uniform of its own.
pub(crate) struct NormalPass {
    atlas: wgpu::RenderPipeline,
    transformed: wgpu::RenderPipeline,
    /// `Frame::sprite_normals`, zero-padded to the sprite count, vertex slot 2.
    entries: Instances,
    layers: wgpu::Buffer,
    group: wgpu::BindGroup,
    flat: Flat,
}

impl NormalPass {
    /// `world` is the sprite pipelines' world bind group layout, `target` the target pipelines' second one.
    pub(crate) fn new(
        device: &wgpu::Device,
        world: &wgpu::BindGroupLayout,
        target_layout: &wgpu::BindGroupLayout,
    ) -> NormalPass {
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
            flat: Flat::new(device, world, target_layout),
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
        for (n, Batch { space, pipe, range }) in frame.batches.iter().enumerate() {
            if *space != Space::World {
                break;
            }
            if frame.blend(n) != BlendMode::Alpha {
                continue;
            }
            // A material item writes what the same item drawn plainly would.
            let pipe = match *pipe {
                Pipe::Material { family, source, .. } => family.plain(source),
                pipe => pipe,
            };
            self.draw(pass, pipe, range, sources);
        }
    }

    /// Records one world batch of `pipe` into the normal pass.
    fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipe: Pipe,
        range: &std::ops::Range<u32>,
        sources: &NormalSources,
    ) {
        let flat = &self.flat;
        let (pipeline, group, buffer) = match pipe {
            Pipe::Atlas | Pipe::TransformedAtlas => {
                let atlas = pipe == Pipe::Atlas;
                pass.set_pipeline(if atlas {
                    &self.atlas
                } else {
                    &self.transformed
                });
                pass.set_bind_group(0, sources.world, &[]);
                pass.set_bind_group(1, &self.group, &[]);
                pass.set_vertex_buffer(0, sources.sprites.slice(..));
                pass.set_vertex_buffer(1, sources.colors.slice(..));
                pass.set_vertex_buffer(2, self.entries.buffer.slice(..));
                pass.draw(0..6, range.clone());
                return;
            }
            Pipe::Shapes => (&flat.shapes, sources.shape_world, sources.shapes),
            Pipe::TransformedShapes => (
                &flat.transformed_shapes,
                sources.shape_world,
                sources.shapes,
            ),
            Pipe::Target(id) => {
                let Some((_, g)) = sources.target_groups.iter().find(|t| t.0 == id) else {
                    return;
                };
                pass.set_bind_group(1, g, &[]);
                (&flat.targets, sources.shape_world, sources.targets)
            }
            Pipe::Mesh | Pipe::TexturedMesh => {
                let (pipeline, group, buffer) = match pipe {
                    Pipe::Mesh => (&flat.mesh, sources.shape_world, sources.meshes),
                    _ => (&flat.textured, sources.world, sources.textured),
                };
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(range.clone(), 0..1);
                return;
            }
            Pipe::Material { .. } => return,
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..6, range.clone());
    }
}

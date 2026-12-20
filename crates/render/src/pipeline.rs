//! The instanced sprite pipelines: one draw of six vertices per instance. Generated shapes are sampled from a texture
//! array and alpha tested; a game's atlas sprites are sampled from its atlas pages and blended with premultiplied
//! alpha. A frame's batches draw in order, world batches through the game's camera and screen batches through the
//! fixed virtual screen in a letterboxed viewport.

use crate::atlas;
use crate::frame::{
    AtlasInstance, Batch, Family, Frame, Pipe, TargetInstance, screen_camera, screen_camera_in,
};
use crate::gpu::Gpu;
use crate::instance::SpriteInstance;
use crate::light::{Lighting, begin};
use crate::material::Shade;
use crate::mesh::MESH_VERTEX_BYTES;
use crate::mesh_textured::TEXTURED_VERTEX_BYTES;
use crate::normals::NormalSources;
use crate::present::Camera;
use crate::readback::{Readback, RgbaImage};
use crate::sprites::{SPRITE_SIZE, generate_all_layers};
use game::render::{Filter, Quality, TargetId};
use game::text::FontId;
use game::{Atlas, BlendMode, ClipRect, SCREEN_SIZE, ScreenSetup, Space};
use wgpu::util::DeviceExt;

const INSTANCE_BYTES: u64 = std::mem::size_of::<SpriteInstance>() as u64;
const ATLAS_INSTANCE_BYTES: u64 = std::mem::size_of::<AtlasInstance>() as u64;
const TARGET_INSTANCE_BYTES: u64 = std::mem::size_of::<TargetInstance>() as u64;
const INITIAL_CAPACITY: u64 = 1024;
/// Offscreen render target format.
pub const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Background colour, in linear space as wgpu expects for an sRGB target.
pub const CLEAR_COLOR: [f64; 4] = [0.05, 0.05, 0.08, 1.0];
/// A sprite is never drawn smaller than this many pixels per side, so distant enemies do not vanish.
const MIN_QUAD_PIXELS: f32 = 2.0;

/// A vertex buffer of instances that grows to the next power of two when a frame needs more.
pub(crate) struct Instances {
    pub(crate) buffer: wgpu::Buffer,
    capacity: u64,
    stride: u64,
}

impl Instances {
    pub(crate) fn new(device: &wgpu::Device, stride: u64) -> Instances {
        Instances {
            buffer: instance_buffer(device, INITIAL_CAPACITY * stride),
            capacity: INITIAL_CAPACITY,
            stride,
        }
    }

    pub(crate) fn upload(&mut self, gpu: &Gpu, bytes: &[u8]) {
        let count = bytes.len() as u64 / self.stride;
        if count > self.capacity {
            self.capacity = count.next_power_of_two();
            self.buffer = instance_buffer(&gpu.device, self.capacity * self.stride);
        }
        if !bytes.is_empty() {
            gpu.queue.write_buffer(&self.buffer, 0, bytes);
        }
    }
}

/// One pipeline per `BlendMode`, in `BLEND_MODES` order.
type Blended = [wgpu::RenderPipeline; 4];

/// The blend modes in the order `Blended` holds their pipelines.
const BLEND_MODES: [BlendMode; 4] = [
    BlendMode::Alpha,
    BlendMode::Add,
    BlendMode::Multiply,
    BlendMode::Screen,
];

pub struct SpriteRenderer {
    shapes: Blended,
    sprites: Blended,
    transformed_shapes: Blended,
    transformed_sprites: Blended,
    targets: Blended,
    /// Polygons and strokes: plain triangles from `Frame::meshes` (`Pipe::Mesh`).
    mesh: Blended,
    mesh_vertices: Instances,
    /// Textured meshes: triangles from `Frame::textured` sampling the atlas (`Pipe::TexturedMesh`).
    textured: Blended,
    textured_vertices: Instances,
    layout: wgpu::BindGroupLayout,
    target_layout: wgpu::BindGroupLayout,
    /// Nearest, then linear, both clamping to the edge.
    target_samplers: [wgpu::Sampler; 2],
    /// The texture of each render target `DrawItem::Target` items may draw (`set_targets`).
    target_groups: Vec<(TargetId, wgpu::BindGroup)>,
    /// The same targets' views and filters, which material batches of the target family sample.
    target_views: Vec<(TargetId, wgpu::TextureView, Filter)>,
    target_instances: Instances,
    sampler: wgpu::Sampler,
    /// Camera and palette uniforms, world then screen.
    uniforms: [wgpu::Buffer; 2],
    shape_groups: [wgpu::BindGroup; 2],
    atlas_groups: [wgpu::BindGroup; 2],
    /// The uploaded atlas pages, whose layers material batches sample one at a time.
    atlas_view: wgpu::TextureView,
    /// On GL only, each layer of `atlas_view` copied into a 2D texture, which material batches sample there
    /// (`atlas::copies_layers`); made at the first draw after the atlas changes.
    atlas_layers: Vec<wgpu::TextureView>,
    /// What material batches draw with (`Materials::shade`); without it they draw plainly.
    pub shade: Option<Shade>,
    /// Each instance's material parameters, for the atlas and target instances.
    params: [Instances; 2],
    /// The atlas whose pages are uploaded, kept until a frame names another.
    atlas: Option<&'static Atlas>,
    /// The font chain whose glyph atlases are uploaded as the last layers, kept likewise.
    font: Option<FontId>,
    /// Pages swapped in for an atlas's own while the game runs (`replace_atlas_pages`), already checked to decode at
    /// their sizes, with the atlas they replace, and whether they still need uploading.
    swapped: Option<(&'static Atlas, Vec<Vec<u8>>)>,
    pages_stale: bool,
    shape_instances: Instances,
    atlas_instances: Instances,
    /// The atlas instances' colour words (`Frame::sprite_colors`, zero-padded), vertex slot 1 of the atlas pipelines
    /// and slot 2 of the atlas material families.
    sprite_colors: Instances,
    /// The atlas instances' flash words (`Frame::sprite_flashes`, zero-padded), vertex slot 2 of the atlas pipelines.
    sprite_flashes: Instances,
    lighting: Lighting,
    /// Quality tier for lighting effects: `Full` draws soft shadow edges, `Reduced` draws hard shadows only.
    quality: Quality,
    /// Pixel size of the target being drawn to; `render_offscreen` sets it and a window sets it on resize. `[0, 0]`
    /// (the default) turns the minimum quad size and the screen letterbox off.
    pub target_size: [u32; 2],
    /// The game's screen for `draw_frame` (E5); the landscape screen by default.
    screen: ScreenSetup,
    /// For the next `draw_in` only: the placed frame, the screen's size and, with bleed, the target's bounds, which
    /// screen clips map through (`clip_scissor_in`) in place of `clip_scissor` through `areas[1]`.
    pub(crate) clip_frame: Option<ClipFrame>,
}

/// A placed frame, the screen's size and, with bleed, the target's bounds, as `clip_scissor_in` takes them.
pub(crate) type ClipFrame = ([u32; 4], [u16; 2], Option<[u32; 4]>);

impl SpriteRenderer {
    /// Places the game's screen in `draw_frame` from the next frame on (E5 rule 5): screen batches draw in the
    /// setup's viewport and clips map through its frame. Frames must be built with the camera of
    /// `frame::screen_camera_in` for the same setup.
    pub fn set_screen(&mut self, setup: ScreenSetup) {
        self.screen = setup;
    }

    /// Sets the quality tier used by lighting (`Full` draws soft shadow edges, `Reduced` draws hard shadows only).
    pub fn set_quality(&mut self, quality: Quality) {
        self.quality = quality;
    }

    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat) -> SpriteRenderer {
        let device = &gpu.device;
        let layers = generate_all_layers();
        let texels: Vec<u8> = layers.iter().flatten().copied().collect();
        let texture = device.create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("sprites"),
                size: wgpu::Extent3d {
                    width: SPRITE_SIZE,
                    height: SPRITE_SIZE,
                    depth_or_array_layers: layers.len() as u32,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &texels,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let uniforms = [0, 1].map(|_| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("camera"),
                size: 16 + 16 * 16 + 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue
                .write_buffer(&buffer, 16, bytemuck::cast_slice(&palette_linear()));
            buffer
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: if binding == 2 {
                wgpu::ShaderStages::FRAGMENT
            } else {
                wgpu::ShaderStages::VERTEX_FRAGMENT
            },
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, texture_entry(wgpu::TextureViewDimension::D2Array)),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let target_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("target"),
            // The texture as the shapes' binding 1 (both stages), the sampler as their binding 2 (fragment only).
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    ..entry(1, texture_entry(wgpu::TextureViewDimension::D2))
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    ..entry(
                        2,
                        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    )
                },
            ],
        });
        let target_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&layout), Some(&target_layout)],
                immediate_size: 0,
            });
        let target_samplers = [wgpu::FilterMode::Nearest, wgpu::FilterMode::Linear].map(|f| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: f,
                min_filter: f,
                ..Default::default()
            })
        });
        let shader = |source| device.create_shader_module(source);
        let quad = &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32, 2 => Uint32];
        let atlas =
            &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint32x2, 3 => Uint32];
        let target_attributes = &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Uint32, 4 => Uint32];
        let mesh_attributes = &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32];
        let textured_attributes =
            &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint32, 3 => Uint32];
        let blended =
            |module: wgpu::ShaderModule, step, attributes: &[wgpu::VertexAttribute], plain| {
                BLEND_MODES.map(|mode| {
                    let target = blend_target(target_format, mode, plain);
                    let layout = match step {
                        (TARGET_INSTANCE_BYTES, _) => &target_pipeline_layout,
                        _ => &pipeline_layout,
                    };
                    make_pipeline_stepped(device, layout, &module, step, attributes, target)
                })
            };
        // The atlas pipelines also read each instance's colour word (`Frame::sprite_colors`) from slot 1 and its
        // flash word (`Frame::sprite_flashes`) from slot 2.
        let color_attr = color_word_attribute(4);
        let flash_attr = color_word_attribute(5);
        let tinted = |module: wgpu::ShaderModule| {
            BLEND_MODES.map(|mode| {
                let buffers = [
                    Some(wgpu::VertexBufferLayout {
                        array_stride: ATLAS_INSTANCE_BYTES,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: atlas,
                    }),
                    Some(color_word_layout(&color_attr)),
                    Some(color_word_layout(&flash_attr)),
                ];
                let target = blend_target(target_format, mode, false);
                make_pipeline_buffers(device, &pipeline_layout, &module, &buffers, target)
            })
        };
        let instance = wgpu::VertexStepMode::Instance;
        let shapes = blended(
            shader(wgpu::include_wgsl!("shaders/sprite.wgsl")),
            (INSTANCE_BYTES, instance),
            quad,
            true,
        );
        let sprites = tinted(shader(wgpu::include_wgsl!("shaders/atlas.wgsl")));
        let transformed_shapes = blended(
            shader(wgpu::include_wgsl!("shaders/shape_transform.wgsl")),
            (INSTANCE_BYTES, instance),
            quad,
            true,
        );
        let transformed_sprites =
            tinted(shader(wgpu::include_wgsl!("shaders/atlas_transform.wgsl")));
        let targets = blended(
            shader(wgpu::include_wgsl!("shaders/target.wgsl")),
            (TARGET_INSTANCE_BYTES, instance),
            target_attributes,
            false,
        );
        let mesh = blended(
            shader(wgpu::include_wgsl!("shaders/mesh.wgsl")),
            (MESH_VERTEX_BYTES, wgpu::VertexStepMode::Vertex),
            mesh_attributes,
            false,
        );
        let textured = blended(
            shader(wgpu::include_wgsl!("shaders/mesh_textured.wgsl")),
            (TEXTURED_VERTEX_BYTES, wgpu::VertexStepMode::Vertex),
            textured_attributes,
            false,
        );
        let light_format = crate::compose::effect_format(&crate::compose::device_caps(gpu));
        let lighting = Lighting::new(
            device,
            &pipeline_layout,
            [&layout, &target_layout],
            [target_format, light_format],
        );
        let shape_groups = bind_groups(device, &layout, &uniforms, &view, &sampler);
        let atlas_view = atlas::upload(gpu, None);
        let atlas_groups = bind_groups(device, &layout, &uniforms, &atlas_view, &sampler);
        SpriteRenderer {
            shapes,
            sprites,
            transformed_shapes,
            transformed_sprites,
            targets,
            mesh,
            mesh_vertices: Instances::new(device, MESH_VERTEX_BYTES),
            textured,
            textured_vertices: Instances::new(device, TEXTURED_VERTEX_BYTES),
            layout,
            target_layout,
            target_samplers,
            target_groups: Vec::new(),
            target_views: Vec::new(),
            target_instances: Instances::new(device, TARGET_INSTANCE_BYTES),
            sampler,
            uniforms,
            shape_groups,
            atlas_groups,
            atlas_view,
            atlas_layers: Vec::new(),
            shade: None,
            params: [0, 1].map(|_| Instances::new(device, 16)),
            atlas: None,
            font: None,
            swapped: None,
            pages_stale: false,
            shape_instances: Instances::new(device, INSTANCE_BYTES),
            atlas_instances: Instances::new(device, ATLAS_INSTANCE_BYTES),
            sprite_colors: Instances::new(device, COLOR_WORD_BYTES),
            sprite_flashes: Instances::new(device, COLOR_WORD_BYTES),
            lighting,
            quality: Quality::Full,
            target_size: [0, 0],
            screen: ScreenSetup::default(),
            clip_frame: None,
        }
    }

    /// The render targets `DrawItem::Target` items draw from: each id's texture and filter. Items naming any
    /// other id draw nothing.
    pub fn set_targets(&mut self, gpu: &Gpu, targets: &[(TargetId, &wgpu::TextureView, Filter)]) {
        let views = targets.iter().map(|(id, v, f)| (*id, (*v).clone(), *f));
        self.target_views = views.collect();
        self.target_groups = targets
            .iter()
            .map(|(id, view, filter)| {
                let sampler = &self.target_samplers[usize::from(*filter == Filter::Linear)];
                let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.target_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        },
                    ],
                });
                (*id, group)
            })
            .collect();
    }

    /// Records one clear and one instanced draw of shape instances into `encoder`. Uploads through the queue, so
    /// submit the encoder after.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        camera: &Camera,
        instances: &[SpriteInstance],
        clear: [f64; 4],
    ) {
        let frame = Frame::from_shapes(instances);
        self.draw_frame(gpu, encoder, target, camera, &frame, clear);
    }

    /// Draws the atlas it is drawing with `pages` (PNG bytes, page by page) from the next frame on, as when its
    /// files change while the game runs. Refused, keeping the pages drawing, before any atlas has drawn and unless
    /// every page decodes as 8-bit RGBA at the size of the page it replaces: sprite rectangles are built into the
    /// game, so a repack that moves them needs a rebuild. A frame of another atlas draws that atlas's own pages.
    pub fn replace_atlas_pages(&mut self, pages: Vec<Vec<u8>>) -> anyhow::Result<()> {
        let atlas = self
            .atlas
            .ok_or_else(|| anyhow::anyhow!("no atlas has drawn yet"))?;
        let old = atlas::decode_pages(atlas)?;
        let (have, got) = (old.len(), pages.len());
        anyhow::ensure!(
            have == got,
            "the atlas has {have} page(s), not {got}; rebuild the game"
        );
        for (n, (bytes, old)) in pages.iter().zip(&old).enumerate() {
            let [w, h] = atlas::decode_page(bytes)?.size;
            let [ow, oh] = old.size;
            anyhow::ensure!(
                [w, h] == old.size,
                "page {n} is {w}x{h}, not {ow}x{oh}; rebuild the game to pick up a new layout"
            );
        }
        self.adopt_pages(atlas, pages);
        Ok(())
    }

    /// The light pass, for reading its normal buffer back (`Capturer::capture_normals`).
    pub(crate) fn lighting_mut(&mut self) -> &mut Lighting {
        &mut self.lighting
    }

    /// The atlas this renderer draws, once a frame has named one.
    pub(crate) fn atlas(&self) -> Option<&'static Atlas> {
        self.atlas
    }

    /// Draws `pages`, already checked against `atlas`, in place of `atlas`'s own whenever `atlas` is the one drawn,
    /// from the next frame on (or from the first frame that draws it).
    pub(crate) fn adopt_pages(&mut self, atlas: &'static Atlas, pages: Vec<Vec<u8>>) {
        (self.swapped, self.pages_stale) = (Some((atlas, pages)), true);
    }

    /// Records one clear and the frame's batches, in order, into `encoder`. Uploads through the queue, so submit the
    /// encoder after.
    pub fn draw_frame(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        camera: &Camera,
        frame: &Frame,
        clear: [f64; 4],
    ) {
        let [w, h] = self.target_size;
        let (_, viewport) = screen_camera_in(&self.screen, [w, h]);
        let bleed = self.screen.screen.bleed.then_some([0, 0, w, h]);
        self.clip_frame = Some((
            self.screen.place([w, h]).rect,
            self.screen.screen.size,
            bleed,
        ));
        let areas = [[0, 0, w, h], viewport];
        self.draw_in(gpu, encoder, target, camera, frame, Some(clear), areas);
    }

    /// `draw_frame` with the world batches and their lighting in `areas[0]` and the screen batches in `areas[1]`
    /// (each `[x, y, w, h]` of the target, which is `target_size` pixels), over what is drawn already when `clear`
    /// is `None`. The world camera's minimum quad size follows `areas[0]`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_in(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        camera: &Camera,
        frame: &Frame,
        clear: Option<[f64; 4]>,
        areas: [[u32; 4]; 2],
    ) {
        self.draw_once(gpu, encoder, target, camera, frame, clear, areas);
        self.clip_frame = None;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_once(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        camera: &Camera,
        frame: &Frame,
        clear: Option<[f64; 4]>,
        areas: [[u32; 4]; 2],
    ) {
        let new_atlas = frame
            .atlas
            .filter(|a| !self.atlas.is_some_and(|b| std::ptr::eq(*a, b)));
        let new_font = frame.font.filter(|f| self.font != Some(*f));
        if new_atlas.is_some() || new_font.is_some() || self.pages_stale {
            let (a, f) = (new_atlas.or(self.atlas), new_font.or(self.font));
            let swapped = self.swapped.as_ref();
            let pages = match swapped.filter(|(of, _)| a.is_some_and(|a| std::ptr::eq(*of, a))) {
                Some((_, pages)) => pages.iter().map(|p| atlas::decode_page(p)).collect(),
                None => a.map(atlas::decode_pages).unwrap_or(Ok(Vec::new())),
            };
            let view = atlas::upload_pages(gpu, pages.ok(), f);
            self.pages_stale = false;
            let (device, layout) = (&gpu.device, &self.layout);
            self.atlas_groups = bind_groups(device, layout, &self.uniforms, &view, &self.sampler);
            (self.atlas, self.font, self.atlas_view) = (a, f, view);
            self.atlas_layers.clear();
        }
        if self.atlas_layers.is_empty() && atlas::copies_layers(gpu.adapter.get_info().backend) {
            self.atlas_layers = atlas::layer_copies(gpu, encoder, self.atlas_view.texture());
        }
        self.shape_instances
            .upload(gpu, bytemuck::cast_slice(&frame.shapes));
        self.atlas_instances
            .upload(gpu, bytemuck::cast_slice(&frame.sprites));
        self.target_instances
            .upload(gpu, bytemuck::cast_slice(&frame.targets));
        self.mesh_vertices
            .upload(gpu, bytemuck::cast_slice(&frame.meshes));
        self.textured_vertices
            .upload(gpu, bytemuck::cast_slice(&frame.textured));
        let words = padded_words(&frame.sprite_colors, frame.sprites.len());
        self.sprite_colors.upload(gpu, bytemuck::cast_slice(&words));
        let flashes = padded_words(&frame.sprite_flashes, frame.sprites.len());
        self.sprite_flashes
            .upload(gpu, bytemuck::cast_slice(&flashes));
        let sets = [(&frame.sprite_params, frame.sprites.len())];
        let sets = sets
            .into_iter()
            .chain([(&frame.target_params, frame.targets.len())]);
        for ((params, len), buffer) in sets.zip(&mut self.params) {
            if !params.is_empty() {
                let mut all = params.clone();
                all.resize(len, [0.0; 4]);
                buffer.upload(gpu, bytemuck::cast_slice(&all));
            }
        }
        let size = self.target_size;
        let known = size[0] > 0 && size[1] > 0;
        let (screen, [world_wh, screen_wh]) = (
            frame.screen.unwrap_or_else(screen_camera),
            areas.map(|r| [r[2], r[3]]),
        );
        for (i, (cam, [w, h])) in [(camera, world_wh), (&screen, screen_wh)]
            .into_iter()
            .enumerate()
        {
            let [hx, hy] = cam.half_extent_units;
            let [mx, my] = [w, h].map(|n| MIN_QUAD_PIXELS * f32::from(n > 0) / n.max(1) as f32);
            let uniform = [1.0 / hx, 1.0 / hy, mx * hx, my * hy];
            gpu.queue
                .write_buffer(&self.uniforms[i], 0, bytemuck::bytes_of(&uniform));
            // The screen pass's pixel grid, which snapped screen items round to (`SNAP_BIT`); off for the world.
            let on = i == 1 && known && w > 0 && h > 0;
            let grid = [w as f32, h as f32, f32::from(u8::from(on)), 0.0];
            let at = 16 + 16 * 16;
            gpu.queue
                .write_buffer(&self.uniforms[i], at, bytemuck::bytes_of(&grid));
        }
        let clear = clear.map_or(wgpu::LoadOp::Load, |c| {
            wgpu::LoadOp::Clear(wgpu::Color {
                r: c[0],
                g: c[1],
                b: c[2],
                a: c[3],
            })
        });
        // Below full daylight the world batches go first, then the light pass multiplies them, then the screen
        // batches. Lighting needs the target size, so a renderer that does not know it draws in daylight.
        if frame.ambient == 255 || !known {
            let mut pass = begin(encoder, target, clear, "sprites");
            self.record_batches(gpu, &mut pass, frame, 0..frame.batches.len(), areas);
            return;
        }
        let all = frame.batches.len();
        let split = frame.batches.iter().position(|b| b.space == Space::Screen);
        let (world, screen) = (0..split.unwrap_or(all), split.unwrap_or(all)..all);
        self.record_batches(
            gpu,
            &mut begin(encoder, target, clear, "sprites"),
            frame,
            world,
            areas,
        );
        let group = &self.shape_groups[0];
        let soft = self.quality == Quality::Full;
        let sources = NormalSources {
            world: &self.atlas_groups[0],
            shape_world: &self.shape_groups[0],
            sprites: &self.atlas_instances.buffer,
            colors: &self.sprite_colors.buffer,
            layers: self.atlas_view.texture().depth_or_array_layers(),
            shapes: &self.shape_instances.buffer,
            targets: &self.target_instances.buffer,
            meshes: &self.mesh_vertices.buffer,
            textured: &self.textured_vertices.buffer,
            target_groups: &self.target_groups,
        };
        let groups = (group, &sources);
        self.lighting
            .record(gpu, encoder, target, size, areas[0], frame, groups, soft);
        let load = wgpu::LoadOp::Load;
        self.record_batches(
            gpu,
            &mut begin(encoder, target, load, "screen"),
            frame,
            screen,
            areas,
        );
    }

    /// Records the frame's batches `which` in order into `pass`, in the viewport and scissor `areas[0]`, switching
    /// to the letterbox `areas[1]` at the first screen batch. A clipped batch is cut to its clip through the
    /// letterbox (`clip_scissor`). None of this applies when the target size is unknown.
    fn record_batches(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &Frame,
        which: std::ops::Range<usize>,
        areas: [[u32; 4]; 2],
    ) {
        let (known, [x, y, w, h]) = (self.target_size[0] > 0 && self.target_size[1] > 0, areas[0]);
        if known {
            pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, w, h);
        }
        let (mut in_screen, mut clipped) = (false, false);
        for (n, Batch { space, pipe, range }) in frame.batches[which.clone()].iter().enumerate() {
            let mode = frame.blend(which.start + n);
            let b = BLEND_MODES.iter().position(|m| *m == mode).unwrap_or(0);
            let s = usize::from(*space == Space::Screen);
            if s == 1 && !in_screen && known {
                // Screen batches come last; a target too small for any letterbox shows none of them.
                if areas[1][2] == 0 || areas[1][3] == 0 {
                    break;
                }
                let [x, y, w, h] = areas[1].map(|n| n as f32);
                pass.set_viewport(x, y, w, h, 0.0, 1.0);
                in_screen = true;
            }
            let clip = frame.clip(which.start + n).filter(|_| s == 1 && known);
            if let Some(clip) = clip {
                let [x, y, w, h] = match self.clip_frame {
                    Some((frame, size, bleed)) => clip_scissor_in(clip, frame, size, bleed),
                    None => clip_scissor(clip, areas[1]),
                };
                if w == 0 || h == 0 {
                    continue;
                }
                pass.set_scissor_rect(x, y, w, h);
                clipped = true;
            } else if clipped {
                let [x, y, w, h] = areas[0];
                pass.set_scissor_rect(x, y, w, h);
                clipped = false;
            }
            if let Pipe::Material {
                family,
                source,
                material,
            } = *pipe
                && self.draw_material(gpu, pass, (family, source, material), s, areas, range)
            {
                continue;
            }
            // A material batch without a pipeline draws plainly.
            let pipe = match pipe {
                Pipe::Material { family, source, .. } => &family.plain(*source),
                pipe => pipe,
            };
            let (pipeline, group, buffer) = match pipe {
                Pipe::Shapes => (
                    &self.shapes[b],
                    &self.shape_groups[s],
                    &self.shape_instances,
                ),
                Pipe::Atlas => (
                    &self.sprites[b],
                    &self.atlas_groups[s],
                    &self.atlas_instances,
                ),
                Pipe::TransformedShapes => (
                    &self.transformed_shapes[b],
                    &self.shape_groups[s],
                    &self.shape_instances,
                ),
                Pipe::TransformedAtlas => (
                    &self.transformed_sprites[b],
                    &self.atlas_groups[s],
                    &self.atlas_instances,
                ),
                Pipe::Target(id) => {
                    let Some((_, g)) = self.target_groups.iter().find(|t| t.0 == *id) else {
                        continue;
                    };
                    pass.set_bind_group(1, g, &[]);
                    (
                        &self.targets[b],
                        &self.shape_groups[s],
                        &self.target_instances,
                    )
                }
                Pipe::Mesh => {
                    pass.set_pipeline(&self.mesh[b]);
                    pass.set_bind_group(0, &self.shape_groups[s], &[]);
                    pass.set_vertex_buffer(0, self.mesh_vertices.buffer.slice(..));
                    pass.draw(range.clone(), 0..1);
                    continue;
                }
                Pipe::TexturedMesh => {
                    pass.set_pipeline(&self.textured[b]);
                    pass.set_bind_group(0, &self.atlas_groups[s], &[]);
                    pass.set_vertex_buffer(0, self.textured_vertices.buffer.slice(..));
                    pass.draw(range.clone(), 0..1);
                    continue;
                }
                Pipe::Material { .. } => continue,
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, buffer.buffer.slice(..));
            if matches!(pipe, Pipe::Atlas | Pipe::TransformedAtlas) {
                pass.set_vertex_buffer(1, self.sprite_colors.buffer.slice(..));
                pass.set_vertex_buffer(2, self.sprite_flashes.buffer.slice(..));
            }
            pass.draw(0..6, range.clone());
        }
    }
}

impl SpriteRenderer {
    /// Records a material batch of `family`, from source `source`, in space `s`; false when the shade has no
    /// pipeline for it, so the batch draws plainly.
    fn draw_material(
        &self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        (family, source, material): (Family, u16, game::render::MaterialId),
        s: usize,
        areas: [[u32; 4]; 2],
        range: &std::ops::Range<u32>,
    ) -> bool {
        let Some(shade) = &self.shade else {
            return false;
        };
        let Some((pipeline, params)) = shade.find(material, family) else {
            return false;
        };
        let mut sampler = &self.sampler;
        let (page, (instances, extra)) = match family {
            Family::Fill => (
                shade.white.clone(),
                (&self.atlas_instances, &self.params[0]),
            ),
            Family::Target => {
                let Some((_, view, filter)) = self.target_views.iter().find(|t| t.0.0 == source)
                else {
                    return true;
                };
                sampler = &self.target_samplers[usize::from(*filter == Filter::Linear)];
                (view.clone(), (&self.target_instances, &self.params[1]))
            }
            _ if !self.atlas_layers.is_empty() => {
                let last = self.atlas_layers.len() - 1;
                let page = self.atlas_layers[usize::from(source).min(last)].clone();
                (page, (&self.atlas_instances, &self.params[0]))
            }
            _ => {
                let page = self
                    .atlas_view
                    .texture()
                    .create_view(&wgpu::TextureViewDescriptor {
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        base_array_layer: u32::from(source)
                            .min(self.atlas_view.texture().depth_or_array_layers() - 1),
                        array_layer_count: Some(1),
                        ..Default::default()
                    });
                (page, (&self.atlas_instances, &self.params[0]))
            }
        };
        let premultiplied = family == Family::Target;
        let source = shade.source(gpu, areas[s], (&page, sampler), premultiplied);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &source, &[]);
        pass.set_bind_group(1, params, &[]);
        pass.set_bind_group(2, &shade.camera(gpu, &self.uniforms[s]), &[]);
        pass.set_vertex_buffer(0, instances.buffer.slice(..));
        pass.set_vertex_buffer(1, extra.buffer.slice(..));
        if family != Family::Target {
            pass.set_vertex_buffer(2, self.sprite_colors.buffer.slice(..));
        }
        pass.draw(0..6, range.clone());
        true
    }
}

/// `clip`, in virtual screen pixels, as a scissor of the target through the letterbox `area`: each edge at
/// `floor(clamp(f, 0, 1) * n)` of the area (render rule 5), so a clip past the screen stops at the area's edge.
pub fn clip_scissor(clip: ClipRect, area: [u32; 4]) -> [u32; 4] {
    let size = SCREEN_SIZE.map(|v| v as u16);
    clip_scissor_in(clip, area, size, None)
}

/// `clip`, in virtual pixels of a screen of `size`, as a scissor through the placed `frame` (E5 rule 5): each edge
/// at `frame.x + floor(v * bw / w)` across (likewise down), in `i64` with floor division. Without `bleed`, `v` is
/// first clamped to the screen, as `clip_scissor` does; with `bleed`, the pixel edges are clamped to those bounds
/// `[x, y, w, h]` instead, so a clip may reach into the bars.
pub fn clip_scissor_in(
    clip: ClipRect,
    frame: [u32; 4],
    size: [u16; 2],
    bleed: Option<[u32; 4]>,
) -> [u32; 4] {
    let edge = |v: i32, axis: usize| {
        let (screen, n, start) = (
            i64::from(size[axis].max(1)),
            i64::from(frame[axis + 2]),
            i64::from(frame[axis]),
        );
        let v = match bleed {
            None => i64::from(v).clamp(0, screen),
            Some(_) => i64::from(v),
        };
        let px = start + (v * n).div_euclid(screen);
        match bleed {
            None => px,
            Some(b) => px.clamp(
                i64::from(b[axis]),
                i64::from(b[axis]) + i64::from(b[axis + 2]),
            ),
        }
    };
    let (x0, y0) = (i32::from(clip.x), i32::from(clip.y));
    let (x1, y1) = (x0 + i32::from(clip.w), y0 + i32::from(clip.h));
    let [left, right] = [x0, x1].map(|v| edge(v, 0));
    let [top, bottom] = [y0, y1].map(|v| edge(v, 1));
    let u = |v: i64| u32::try_from(v.max(0)).unwrap_or(u32::MAX);
    [u(left), u(top), u(right - left), u(bottom - top)]
}

fn texture_entry(view_dimension: wgpu::TextureViewDimension) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension,
        multisampled: false,
    }
}

fn bind_groups(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &[wgpu::Buffer; 2],
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> [wgpu::BindGroup; 2] {
    uniforms.each_ref().map(|u| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: u.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    })
}

/// A pipeline drawing `vs` and `fs` of `shader`, one instance of `stride` bytes per draw instance (none when 0).
pub(crate) fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    stride: u64,
    attributes: &[wgpu::VertexAttribute],
    target: wgpu::ColorTargetState,
) -> wgpu::RenderPipeline {
    let step = (stride, wgpu::VertexStepMode::Instance);
    make_pipeline_stepped(device, layout, shader, step, attributes, target)
}

/// The colour target for blend `mode` (render contract: colours are premultiplied). `plain` targets (the
/// alpha-tested shapes) draw `Alpha` without blending, as they always have.
fn blend_target(
    format: wgpu::TextureFormat,
    mode: BlendMode,
    plain: bool,
) -> wgpu::ColorTargetState {
    use wgpu::{BlendComponent, BlendFactor as F, BlendOperation, BlendState};
    // The alpha channel keeps premultiplied coverage in every mode, so a target composites the same way.
    let color = |src_factor, dst_factor| BlendState {
        color: BlendComponent {
            src_factor,
            dst_factor,
            operation: BlendOperation::Add,
        },
        alpha: BlendComponent::OVER,
    };
    let blend = match mode {
        BlendMode::Alpha if plain => None,
        BlendMode::Alpha => Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        BlendMode::Add => Some(color(F::One, F::One)),
        BlendMode::Multiply => Some(color(F::Dst, F::OneMinusSrcAlpha)),
        BlendMode::Screen => Some(color(F::One, F::OneMinusSrc)),
    };
    wgpu::ColorTargetState {
        format,
        blend,
        write_mask: wgpu::ColorWrites::ALL,
    }
}

/// `make_pipeline` with the vertex buffer stepped per vertex or per instance: `(stride, step)`.
pub(crate) fn make_pipeline_stepped(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    (stride, step_mode): (u64, wgpu::VertexStepMode),
    attributes: &[wgpu::VertexAttribute],
    target: wgpu::ColorTargetState,
) -> wgpu::RenderPipeline {
    let buffers = [(stride > 0).then_some(wgpu::VertexBufferLayout {
        array_stride: stride,
        step_mode,
        attributes,
    })];
    make_pipeline_buffers(device, layout, shader, &buffers, target)
}

/// The colour word of a parallel per-instance colour buffer (CL contract rule 6) at shader `location`: one `u32`
/// per instance, `Rgba::packed` or 0 for "the palette index".
pub(crate) const fn color_word_attribute(location: u32) -> [wgpu::VertexAttribute; 1] {
    [wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint32,
        offset: 0,
        shader_location: location,
    }]
}

/// The per-instance layout of a parallel colour buffer whose attribute is `attribute`.
pub(crate) fn color_word_layout(
    attribute: &[wgpu::VertexAttribute],
) -> wgpu::VertexBufferLayout<'_> {
    wgpu::VertexBufferLayout {
        array_stride: COLOR_WORD_BYTES,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: attribute,
    }
}

/// Size in bytes of one colour word.
pub(crate) const COLOR_WORD_BYTES: u64 = 4;

/// `count` colour words from `words`, zero-padded (a missing word is 0), so a pipeline never reads an earlier
/// frame's words.
pub(crate) fn padded_words(words: &[u32], count: usize) -> Vec<u32> {
    let mut all = words[..words.len().min(count)].to_vec();
    all.resize(count, 0);
    all
}

/// A render pipeline over vertex `buffers` (slot by slot), with entry points `vs` and `fs`.
pub(crate) fn make_pipeline_buffers(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    buffers: &[Option<wgpu::VertexBufferLayout>],
    target: wgpu::ColorTargetState,
) -> wgpu::RenderPipeline {
    make_pipeline_entries(device, layout, shader, buffers, target, ["vs", "fs"])
}

/// `make_pipeline_buffers` with the vertex and fragment entry points named.
pub(crate) fn make_pipeline_entries(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    buffers: &[Option<wgpu::VertexBufferLayout>],
    target: wgpu::ColorTargetState,
    [vs, fs]: [&str; 2],
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sprites"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(target)],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The 16 sRGB palette colours, in `game::Color` order (entry 0 is `Clear`, never drawn), padded with black.
const PALETTE_SRGB: [[u8; 3]; 16] = {
    let mut out = [[0; 3]; 16];
    let mut i = 0;
    while i < game::draw::PALETTE_SRGB.len() {
        out[i] = game::draw::PALETTE_SRGB[i];
        i += 1;
    }
    out
};

/// The clear colour for a game's background: `CLEAR_COLOR` for `None`, else the palette entry in linear space.
pub fn clear_color(background: Option<game::Color>) -> [f64; 4] {
    match background {
        None => CLEAR_COLOR,
        Some(c) => match c.palette_index() {
            Some(n) => palette_linear()[usize::from(n)].map(f64::from),
            None => {
                let [r, g, b] = c.srgb().map(srgb_to_linear);
                [r, g, b, 1.0].map(f64::from)
            }
        },
    }
}

/// The sRGB value the renderer draws `color` with.
pub fn color_srgb(color: game::Color) -> [u8; 3] {
    color.srgb()
}

/// The palette index `color` packs as: its own, or for `Color::Rgba` the nearest palette entry by sRGB distance
/// (`Clear` when its alpha is 0). Paths that draw custom colours exactly carry them beside the index.
pub fn palette_tint(color: game::Color) -> u8 {
    if let Some(n) = color.palette_index() {
        return n;
    }
    let c = color.rgba();
    if c.a == 0 {
        return 0;
    }
    let distance = |[r, g, b]: [u8; 3]| {
        let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
        d(r, c.r) + d(g, c.g) + d(b, c.b)
    };
    let named = &game::draw::PALETTE_SRGB;
    (1..named.len())
        .min_by_key(|&n| distance(named[n]))
        .map_or(1, |n| n as u8)
}

fn palette_linear() -> [[f32; 4]; 16] {
    let lin = srgb_to_linear;
    PALETTE_SRGB.map(|[r, g, b]| [lin(r), lin(g), lin(b), 1.0])
}

fn srgb_to_linear(b: u8) -> f32 {
    let s = f32::from(b) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn instance_buffer(device: &wgpu::Device, bytes: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: bytes,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Renders `instances` into a fresh `Rgba8UnormSrgb` texture of `size` and reads it back. The renderer must have been
/// created with `OFFSCREEN_FORMAT`.
pub fn render_offscreen(
    gpu: &Gpu,
    renderer: &mut SpriteRenderer,
    size: [u32; 2],
    camera: &Camera,
    instances: &[SpriteInstance],
) -> anyhow::Result<RgbaImage> {
    render_offscreen_clear(gpu, renderer, size, camera, instances, CLEAR_COLOR)
}

/// `render_offscreen` with a chosen clear colour (linear RGBA).
pub fn render_offscreen_clear(
    gpu: &Gpu,
    renderer: &mut SpriteRenderer,
    size: [u32; 2],
    camera: &Camera,
    instances: &[SpriteInstance],
    clear: [f64; 4],
) -> anyhow::Result<RgbaImage> {
    let frame = Frame::from_shapes(instances);
    render_frame_offscreen(gpu, renderer, size, camera, &frame, clear)
}

/// Renders `frame` into a fresh `Rgba8UnormSrgb` texture of `size` and reads it back. The renderer must have been
/// created with `OFFSCREEN_FORMAT`.
pub fn render_frame_offscreen(
    gpu: &Gpu,
    renderer: &mut SpriteRenderer,
    size: [u32; 2],
    camera: &Camera,
    frame: &Frame,
    clear: [f64; 4],
) -> anyhow::Result<RgbaImage> {
    anyhow::ensure!(
        size[0] > 0 && size[1] > 0,
        "offscreen size must be non-zero"
    );
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    renderer.target_size = size;
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    renderer.draw_frame(gpu, &mut encoder, &view, camera, frame, clear);
    let readback = Readback::new(gpu, size);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    readback.finish(gpu)
}

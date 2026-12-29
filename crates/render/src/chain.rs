//! The post chain executor (render contract, Fixed rule 11 and Decision 5). A chain runs over an area of a texture:
//! the area is copied into one of two pool textures of its size, each pass reads one and writes the other, and the
//! result is copied back into the area, so nothing outside it changes. A pass that cannot run is the identity.

use crate::atlas::{Page, decode_pages};
use crate::compose::{GameFrame, fill};
use crate::gpu::Gpu;
use crate::light::begin;
use crate::pipeline::OFFSCREEN_FORMAT;
use crate::plan::Pass;
use crate::plan::uniforms::{frame_uniforms_px, param_block};
use crate::pool::{Pool, Slot, copy_rect};
use crate::post::{BloomStep, BloomTexture, Builtin, bloom, builtin};
use crate::scope::{Made, made};
use crate::shader::{ShaderError, ShaderErrorKind, ShaderSet, ShaderState, compose, own_lines};
use fixed::Fx;
use game::render::{Filter, PostPass, Quality, ShaderKind, ShaderSource, TargetId, TextureRef};
use game::{AtlasRect, SpriteId};
use std::collections::BTreeMap;
use wgpu::util::DeviceExt;

/// Draws a chain's result back into an `OFFSCREEN_FORMAT` texture, texel for texel.
const COPY: ShaderSource = ShaderSource::post(
    "builtin-copy",
    "fn post(i: LnPostIn) -> vec4<f32> {\n    return ln_source_px(vec2<i32>(i.px));\n}\n",
);

/// One shader run: the input and the extra textures drawn through a pipeline with its parameters into all of the
/// output.
struct Step<'a>(
    wgpu::RenderPipeline,
    [[Fx; 4]; 4],
    &'a wgpu::TextureView,
    [Option<&'a wgpu::TextureView>; 2],
    &'a Slot,
);

// A uniform may be rewritten only after its previous encoder has been
// submitted. Keep separate slots for distinct draws in the same submission.
struct Binding {
    buffer: wgpu::Buffer,
    bytes: Vec<u8>,
    views: Vec<wgpu::TextureView>,
    group: wgpu::BindGroup,
}

#[derive(Default)]
struct Bindings {
    slots: Vec<Binding>,
    used: usize,
}

/// The post pipelines and what they bind: the frame block (group 0), then the parameters, two extra textures and
/// the input (group 1), every texture sampled linearly and clamped to its edge.
pub struct Chain {
    bindings: [Bindings; 2],
    groups: [wgpu::BindGroupLayout; 2],
    layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    /// A transparent texel for an unset extra slot.
    blank: wgpu::TextureView,
    /// Sprite frames bound to extra slots, each copied out of its atlas page once.
    sprites: Vec<((SpriteId, AtlasRect), wgpu::TextureView)>,
    /// The frame's quality tier, which sets bloom's levels.
    pub quality: Quality,
    /// The game's screen and the output's size, for a screen other than the landscape one: a transition is placed
    /// through its frame (`Builtin::on_screen`, E5 rule 6).
    pub screen: Option<(game::ScreenSetup, [u32; 2])>,
    /// What the passes draw into: linear colour in half floats (render contract, integration notes), so 8-bit
    /// rounding happens once, when the chain's result is drawn back into its target; `Rgba8Unorm` on a device that
    /// cannot render to half floats (`effect_format`).
    format: wgpu::TextureFormat,
    /// Built-in pipelines, made on first use; until one is ready its pass is the identity.
    pipelines: BTreeMap<&'static str, Made<wgpu::RenderPipeline>>,
    /// The game's post shaders, by name, made from the shader set of `generation`: a pipeline, one whose error scope
    /// has not resolved, or why there is none.
    pub custom: BTreeMap<String, Made<wgpu::RenderPipeline>>,
    generation: Option<u64>,
    /// Shaders whose pipelines are made to fail inside their error scope (`Composer::force_pipeline_error`).
    broken: Vec<String>,
    /// The custom shaders that could not run since the composer last took this list, in the order met.
    pub fallbacks: Vec<ShaderError>,
}

fn entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    }
}

fn post_pass(pass: &Pass) -> Option<&PostPass> {
    match pass {
        Pass::Post { pass, .. } => Some(pass),
        _ => None,
    }
}

impl Chain {
    /// The post layouts and sampler on `gpu`; pipelines are made when first needed.
    pub fn new(gpu: &Gpu) -> Chain {
        let device = &gpu.device;
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let mut pass = vec![entry(0, uniform)];
        pass.extend((1..7).map(|b| entry(b, if b % 2 == 1 { texture } else { sampler })));
        let groups = [vec![entry(0, uniform)], pass].map(|entries| {
            let label = Some("post");
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label,
                entries: &entries,
            })
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post"),
            bind_group_layouts: &[Some(&groups[0]), Some(&groups[1])],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let blank = crate::pool::slot(gpu, [1, 1]).view;
        fill(gpu, &blank, [0.0; 4]);
        let (sprites, pipelines) = (Vec::new(), BTreeMap::new());
        Chain {
            bindings: Default::default(),
            groups,
            layout,
            sampler,
            blank,
            sprites,
            quality: Quality::Full,
            screen: None,
            format: crate::compose::effect_format(&crate::compose::device_caps(gpu)),
            pipelines,
            custom: BTreeMap::new(),
            generation: None,
            broken: Vec::new(),
            fallbacks: Vec::new(),
        }
    }

    /// Runs the post passes of `chain` in order over `area` (`[x, y, w, h]`) of `target` and submits. `frame` is the
    /// game frame and the output pixels per virtual pixel of the output the target belongs to.
    pub fn run(
        &mut self,
        gpu: &Gpu,
        pool: &mut Pool,
        (target, area): (&Slot, [u32; 4]),
        chain: &[Pass],
        frame: (&GameFrame, f32),
        drawn: &[(TargetId, Slot, Filter)],
    ) {
        self.begin_submission();
        let size = [area[2], area[3]];
        let (mut a, mut b) = (
            pool.take_as(gpu, size, self.format),
            pool.take_as(gpu, size, self.format),
        );
        let source = pool.take(gpu, size);
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        copy_rect(&mut enc, target, area, &source, [0, 0]);
        let mut ran = false;
        for pass in chain.iter().filter_map(post_pass) {
            if let Some(steps) = bloom(pass, size, self.quality) {
                let input = if ran { &a } else { &source };
                if self.bloom(gpu, (&mut enc, pool), &steps, [input, &b], frame) {
                    std::mem::swap(&mut a, &mut b);
                    ran = true;
                }
                continue;
            }
            let (single, pipeline) = match (builtin(pass), pass) {
                (Some(b), _) => {
                    let pipeline = self.builtin_pipeline(gpu, b.shader).cloned();
                    let b = match self.screen {
                        Some((setup, out)) => {
                            let frame = setup.scaled(out, size).place(size).rect;
                            b.on_screen(frame, setup.screen.size)
                        }
                        None => b,
                    };
                    (b, pipeline)
                }
                (
                    None,
                    PostPass::Custom {
                        shader,
                        params,
                        textures,
                    },
                ) => {
                    let (params, textures) = (*params, *textures);
                    let b = Builtin {
                        shader,
                        params,
                        textures,
                    };
                    (b, self.custom_pipeline(shader))
                }
                _ => continue,
            };
            let Some(pipeline) = pipeline else {
                continue;
            };
            let input = if ran { &a } else { &source };
            let owned = single
                .textures
                .map(|t| t.and_then(|t| self.texture(gpu, t, drawn)));
            let extras = [owned[0].as_ref(), owned[1].as_ref()];
            let step = Step(pipeline, single.params, &input.view, extras, &b);
            self.step(gpu, &mut enc, step, frame);
            std::mem::swap(&mut a, &mut b);
            ran = true;
        }
        let copy = self.builtin_pipeline(gpu, COPY.name).cloned();
        let (true, Some(copy)) = (ran, copy) else {
            return;
        };
        let copy = Step(copy, [[Fx::ZERO; 4]; 4], &a.view, [None; 2], &source);
        self.step(gpu, &mut enc, copy, frame);
        let whole = [0, 0, size[0], size[1]];
        copy_rect(&mut enc, &source, whole, target, [area[0], area[1]]);
        gpu.queue.submit([enc.finish()]);
    }

    /// Records a bloom's steps from `input` to `output`, its levels in pool textures; false when a step has no
    /// pipeline, so the whole bloom is the identity.
    fn bloom(
        &mut self,
        gpu: &Gpu,
        (enc, pool): (&mut wgpu::CommandEncoder, &mut Pool),
        steps: &[BloomStep],
        [input, output]: [&Slot; 2],
        frame: (&GameFrame, f32),
    ) -> bool {
        let mut levels = vec![(BloomTexture::Input, input.clone())];
        for s in steps {
            let out = match s.output {
                BloomTexture::Output => output.clone(),
                // Levels are in the chain's format too, so on half floats 8-bit rounding does not build up from
                // level to level.
                _ => pool.take_as(gpu, s.size, self.format),
            };
            levels.push((s.output, out.clone()));
            let find = |t| levels.iter().find(|l| l.0 == t).map(|l| l.1.view.clone());
            let (Some(from), extra) = (find(s.input), s.extra.and_then(find)) else {
                return false;
            };
            let Some(pipeline) = self.builtin_pipeline(gpu, s.shader).cloned() else {
                return false;
            };
            let step = Step(pipeline, s.params, &from, [extra.as_ref(), None], &out);
            self.step(gpu, enc, step, frame);
        }
        true
    }

    /// Records one step.
    fn step(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        step: Step,
        f: (&GameFrame, f32),
    ) {
        let Step(pipeline, params, input, extras, output) = step;
        let (g, virtual_px) = f;
        let block = frame_uniforms_px(g.tick, g.tick_rate, g.alpha, output.size, virtual_px);
        let blank = self.blank.clone();
        let [e0, e1] = extras.map(|e| e.unwrap_or(&blank));
        let frame_group = self.group(gpu, 0, bytemuck::bytes_of(&block), &[]);
        let pass_group = self.group(gpu, 1, &param_block(&params), &[e0, e1, input]);
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let mut pass = begin(enc, &output.view, clear, "post");
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &frame_group, &[]);
        pass.set_bind_group(1, &pass_group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn begin_submission(&mut self) {
        for bindings in &mut self.bindings {
            bindings.used = 0;
        }
    }

    fn group(
        &mut self,
        gpu: &Gpu,
        index: usize,
        bytes: &[u8],
        views: &[&wgpu::TextureView],
    ) -> wgpu::BindGroup {
        let cache = &mut self.bindings[index];
        // Most consecutive passes use the same frame block. Bloom can
        // change resolution mid-chain, so compare the complete block.
        if index == 0 && cache.used != 0 {
            let last = &cache.slots[cache.used - 1];
            if last.bytes == bytes {
                return last.group.clone();
            }
        }
        let slot = cache.used;
        cache.used += 1;
        let layout = &self.groups[index];
        if let Some(binding) = cache.slots.get_mut(slot) {
            if binding.bytes != bytes {
                gpu.queue.write_buffer(&binding.buffer, 0, bytes);
                binding.bytes.copy_from_slice(bytes);
            }
            if !binding.views.iter().eq(views.iter().copied()) {
                binding.group = Self::bind(gpu, layout, &self.sampler, &binding.buffer, views);
                binding.views.clear();
                binding.views.extend(views.iter().copied().cloned());
            }
            return binding.group.clone();
        }
        let buffer = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("post"),
                contents: bytes,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let group = Self::bind(gpu, layout, &self.sampler, &buffer, views);
        cache.slots.push(Binding {
            buffer,
            bytes: bytes.to_vec(),
            views: views.iter().copied().cloned().collect(),
            group: group.clone(),
        });
        group
    }

    fn bind(
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        buffer: &wgpu::Buffer,
        views: &[&wgpu::TextureView],
    ) -> wgpu::BindGroup {
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }];
        for (k, view) in views.iter().enumerate() {
            let binding = 1 + 2 * k as u32;
            let resource = wgpu::BindingResource::TextureView(view);
            entries.push(wgpu::BindGroupEntry { binding, resource });
            let resource = wgpu::BindingResource::Sampler(sampler);
            entries.push(wgpu::BindGroupEntry {
                binding: binding + 1,
                resource,
            });
        }
        let label = Some("post");
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label,
            layout,
            entries: &entries,
        })
    }

    /// The texture a pass's extra slot names: a target drawn this frame, or a sprite frame, copied out of its atlas
    /// page the first time.
    pub(crate) fn texture(
        &mut self,
        gpu: &Gpu,
        t: TextureRef,
        drawn: &[(TargetId, Slot, Filter)],
    ) -> Option<wgpu::TextureView> {
        let (sprite, frame) = match t {
            TextureRef::Target(id) => {
                return drawn.iter().rfind(|d| d.0 == id).map(|d| d.1.view.clone());
            }
            TextureRef::Sprite { sprite, frame } => (sprite, frame),
        };
        let rect = sprite.rect(frame)?;
        let key = (sprite, rect);
        if let Some((_, view)) = self.sprites.iter().find(|s| s.0 == key) {
            return Some(view.clone());
        }
        let pages = decode_pages(sprite.atlas()).ok()?;
        let page = pages.get(usize::from(rect.page))?;
        let view = upload_rect(gpu, page, rect)?;
        self.sprites.push((key, view.clone()));
        Some(view)
    }

    /// The pipeline of built-in shader `name`, made the first time it is asked for.
    fn builtin_pipeline(&mut self, gpu: &Gpu, name: &'static str) -> Option<&wgpu::RenderPipeline> {
        if !self.pipelines.contains_key(name) {
            let mut sources = crate::post::ALL_SHADERS.iter().chain([&COPY]);
            let source = sources.find(|s| s.name == name)?;
            let format = if name == COPY.name {
                OFFSCREEN_FORMAT
            } else {
                self.format
            };
            let composed = compose(ShaderKind::Post, source.wgsl);
            let made = create(gpu, &self.layout, (name, 0), &composed, false, format);
            if let Some(e) = made.error() {
                eprintln!("render: {e}");
            }
            self.pipelines.insert(name, made);
        }
        let made = self.pipelines.get_mut(name)?;
        made.settle();
        made.ready()
    }

    /// Makes every built-in post pipeline now and reports where each stands, sorted by name.
    pub fn builtin_status(&mut self, gpu: &Gpu) -> Vec<(String, ShaderState)> {
        let names = crate::post::ALL_SHADERS
            .iter()
            .chain([&COPY])
            .map(|s| s.name);
        let mut status = Vec::new();
        for name in names {
            self.builtin_pipeline(gpu, name);
            let made = self.pipelines.get(name);
            let state = match (
                made.and_then(Made::error),
                made.is_some_and(Made::is_pending),
            ) {
                (Some(e), _) => ShaderState::FellBack(e.clone()),
                (None, true) => ShaderState::Pending,
                _ => ShaderState::Ready,
            };
            status.push((name.to_string(), state));
        }
        status.sort_by(|a, b| a.0.cmp(&b.0));
        status
    }

    /// Makes a pipeline for every post shader of `set` that passed its checks, once per generation of the set; a
    /// shader that fell back keeps its error.
    pub fn sync(&mut self, gpu: &Gpu, set: &ShaderSet) {
        self.custom.values_mut().for_each(Made::settle);
        if self.generation == Some(set.generation()) {
            return;
        }
        self.custom.clear();
        for (name, state) in set.status() {
            let made = match (state, set.shader(&name)) {
                (ShaderState::FellBack(e), _) => Made::Failed(e),
                (_, Some(c)) if c.kind == ShaderKind::Post => {
                    let broken = self.broken.contains(&name);
                    let shader = (name.as_str(), own_lines(c));
                    create(gpu, &self.layout, shader, &c.composed, broken, self.format)
                }
                _ => continue,
            };
            self.custom.insert(name, made);
        }
        self.generation = Some(set.generation());
    }

    /// Makes the pipeline of `name` fail inside its error scope from now on, and the game's pipelines again.
    pub fn break_pipeline(&mut self, gpu: &Gpu, set: &ShaderSet, name: &str) {
        self.broken.push(name.to_string());
        self.generation = None;
        self.sync(gpu, set);
    }

    /// The pipeline of the game's post shader `name`; `None`, noted in `fallbacks`, when it is unknown, failed its
    /// checks or its pipeline failed.
    fn custom_pipeline(&mut self, name: &str) -> Option<wgpu::RenderPipeline> {
        let error = match self.custom.get(name) {
            Some(Made::Ready(pipeline)) => return Some(pipeline.clone()),
            // Drawn as the identity until the browser answers, with nothing to report yet.
            Some(Made::Pending(_)) => return None,
            Some(Made::Failed(e)) => e.clone(),
            None => {
                let message = format!("no post shader named `{name}` is registered");
                ShaderError::new(name, ShaderErrorKind::Unknown, None, message)
            }
        };
        self.fallbacks.push(error);
        None
    }
}

/// A post pipeline for shader `name`, whose file is the first `own_lines` lines of `composed`, created inside a
/// validation error scope so a driver's or browser's refusal is an error and never a panic (Fixed rule 12; on the
/// web it stays pending until the scope resolves). `broken` names a fragment entry point that does not exist, the
/// test hook for such a refusal.
fn create(
    gpu: &Gpu,
    layout: &wgpu::PipelineLayout,
    (name, own_lines): (&str, u32),
    composed: &str,
    broken: bool,
    format: wgpu::TextureFormat,
) -> Made<wgpu::RenderPipeline> {
    let device = &gpu.device;
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(name),
        source: wgpu::ShaderSource::Wgsl(composed.into()),
    });
    let fs = if broken {
        "ln_post_refused"
    } else {
        "ln_post_fs"
    };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(name),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("ln_post_vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    made(pipeline, name, own_lines, scope, &module)
}

/// `rect` of `page` as its own sampleable sRGB texture; `None` when the rectangle is empty or leaves the page.
fn upload_rect(gpu: &Gpu, page: &Page, rect: AtlasRect) -> Option<wgpu::TextureView> {
    let [x, y, w, h] = [rect.x, rect.y, rect.w, rect.h].map(u32::from);
    if w == 0 || h == 0 || x + w > page.size[0] || y + h > page.size[1] {
        return None;
    }
    let rows = (y..y + h).flat_map(|r| {
        let start = ((r * page.size[0] + x) * 4) as usize;
        page.rgba[start..start + (w * 4) as usize].iter().copied()
    });
    let rgba: Vec<u8> = rows.collect();
    let size = wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("post sprite"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(4 * w),
        rows_per_image: Some(h),
    };
    gpu.queue
        .write_texture(texture.as_image_copy(), &rgba, layout, size);
    Some(texture.create_view(&Default::default()))
}

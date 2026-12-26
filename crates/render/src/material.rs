//! Material pipelines (render contract, the WGSL ABI and Fixed rules 10 and 12). Each material shader a game
//! registers is composed with the engine's family entry points (`shader/families.wgsl`) and made into one pipeline
//! per vertex stage it draws with. A material that has no pipeline draws its items plainly.

use crate::compose::GameFrame;
use crate::frame::{Family, Frame, Pipe};
use crate::gpu::Gpu;
use crate::pipeline::OFFSCREEN_FORMAT;
use crate::plan::uniforms::{frame_uniforms_px, param_block};
use crate::scope::{Made, Scoped, made};
use crate::shader::{ShaderError, ShaderErrorKind, ShaderSet, ShaderState, check, own_lines};
use fixed::Fx;
use game::render::{MaterialId, ShaderKind, ShaderSource, TextureRef};
use std::collections::BTreeMap;
use wgpu::util::DeviceExt;

const FAMILIES: &str = include_str!("shader/families.wgsl");

/// The module a material's pipelines are made from: its composed module (`shader::check`) followed by the family
/// entry points, which `ln_sprite` and the frame block serve for every family.
pub fn family_module(composed: &str) -> String {
    format!("{composed}\n{FAMILIES}")
}

/// The engine's error material: a magenta and black checker of 8 pixel cells over the item's coverage, drawn in
/// place of a material that is unknown or failed while errors are shown (`Materials::show_errors`).
pub const ERROR_MATERIAL: ShaderSource = ShaderSource::material(
    "builtin-error",
    "fn material(i: LnMaterialIn) -> vec4<f32> {
    let cell = vec2<i32>(floor(i.frag_px / 8.0));
    let on = ((cell.x + cell.y) & 1) == 0;
    return select(vec4<f32>(0.0, 0.0, 0.0, 1.0), vec4<f32>(1.0, 0.0, 1.0, 1.0), on) * ln_sprite(i).a;
}
",
);

/// The most materials one draw shades; items of any further material draw plainly (Fixed rule 13).
pub const MAX_MATERIALS: usize = 32;

/// The vertex stages, by `stage`: their entry points, instance strides and instance attributes. Each instance's
/// four parameters follow at location 5 from a second buffer.
const STAGES: [(&str, u64, &[wgpu::VertexAttribute]); 3] = [
    ("ln_atlas_vs", 28, &ATLAS),
    ("ln_transformed_vs", 28, &ATLAS),
    (
        "ln_target_vs",
        40,
        &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Uint32, 4 => Uint32],
    ),
];
const ATLAS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint32x2, 3 => Uint32];

/// Which of `STAGES` draws `family`: atlas sprites and fills share one.
pub fn stage(family: Family) -> usize {
    match family {
        Family::Atlas | Family::Fill => 0,
        Family::TransformedAtlas => 1,
        Family::Target => 2,
    }
}

/// The game's material pipelines and the layouts they bind: the frame block, the source texture and sampler and the
/// draw block (group 0), the parameters and two extra textures (group 1) and the renderer's camera block (group 2).
pub struct Materials {
    /// The three bind group layouts, in group order.
    pub groups: [wgpu::BindGroupLayout; 3],
    layout: wgpu::PipelineLayout,
    /// One opaque white texel, the source a fill samples; and one transparent texel, an unset extra slot.
    white: wgpu::TextureView,
    blank: wgpu::TextureView,
    sampler: wgpu::Sampler,
    /// The game's material shaders by name: a pipeline per vertex stage, or why there are none.
    pub pipelines: BTreeMap<String, Result<Vec<wgpu::RenderPipeline>, ShaderError>>,
    /// On the web, the materials whose error scope has not resolved yet; they draw plainly until it does.
    pub pending: BTreeMap<String, Scoped<Vec<wgpu::RenderPipeline>>>,
    generation: Option<u64>,
    /// Whether unknown and failed materials draw with the error material instead of plainly (Fixed rule 10: while a
    /// `ShaderWatch` is active).
    pub show_errors: bool,
    /// The error material's pipelines, made when errors are first shown.
    error: Option<Made<Vec<wgpu::RenderPipeline>>>,
    /// Shaders whose pipelines are made to fail inside their error scope (`Composer::force_pipeline_error`).
    broken: Vec<String>,
    /// The materials that could not draw since the composer last took this list, in the order met.
    pub fallbacks: Vec<ShaderError>,
    /// The materials past `MAX_MATERIALS` in a draw since the composer last took this list, in the order met.
    pub dropped: Vec<MaterialId>,
}

fn entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    let visibility = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let count = None;
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count,
    }
}

/// A uniform buffer holding `bytes`.
fn uniform(gpu: &Gpu, contents: &[u8]) -> wgpu::Buffer {
    let usage = wgpu::BufferUsages::UNIFORM;
    let desc = wgpu::util::BufferInitDescriptor {
        label: Some("material"),
        contents,
        usage,
    };
    gpu.device.create_buffer_init(&desc)
}

/// A bind group of `resources` at bindings 0, 1, 2 and so on.
fn bind(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    resources: Vec<wgpu::BindingResource>,
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(resources)
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    let (label, entries) = (Some("material"), &entries);
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label,
        layout,
        entries,
    })
}

/// A texture of one texel of `rgba`.
fn texel(gpu: &Gpu, rgba: [u8; 4]) -> wgpu::TextureView {
    let slot = crate::pool::slot(gpu, [1, 1]);
    let c = rgba.map(|v| f64::from(v) / 255.0);
    crate::compose::fill(gpu, &slot.view, c);
    slot.view
}

impl Materials {
    pub fn new(gpu: &Gpu) -> Materials {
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
        let pair = |b: u32| if b % 2 == 1 { texture } else { sampler };
        let groups = [
            vec![
                entry(0, uniform),
                entry(1, texture),
                entry(2, sampler),
                entry(3, uniform),
            ],
            (0..5)
                .map(|b| entry(b, if b == 0 { uniform } else { pair(b) }))
                .collect(),
            vec![entry(0, uniform)],
        ]
        .map(|entries| {
            let desc = wgpu::BindGroupLayoutDescriptor {
                label: Some("material"),
                entries: &entries,
            };
            gpu.device.create_bind_group_layout(&desc)
        });
        let layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("material"),
                bind_group_layouts: &[Some(&groups[0]), Some(&groups[1]), Some(&groups[2])],
                immediate_size: 0,
            });
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Materials {
            groups,
            layout,
            white: texel(gpu, [255; 4]),
            blank: texel(gpu, [0; 4]),
            sampler,
            pipelines: BTreeMap::new(),
            pending: BTreeMap::new(),
            generation: None,
            show_errors: false,
            error: None,
            broken: Vec::new(),
            fallbacks: Vec::new(),
            dropped: Vec::new(),
        }
    }

    /// Makes the pipelines of every material shader of `set` that passed its checks, once per generation of the
    /// set; a shader that fell back keeps its error.
    pub fn sync(&mut self, gpu: &Gpu, set: &ShaderSet) {
        if self.show_errors && self.error.is_none() {
            let e = ERROR_MATERIAL;
            let made = check(e.kind, e.name, e.wgsl)
                .ok()
                .map(|c| self.create(gpu, (e.name, 0), &family_module(&c.composed)));
            self.error = made;
        }
        self.error.iter_mut().for_each(Made::settle);
        for (name, scope) in std::mem::take(&mut self.pending) {
            let mut made = Made::Pending(scope);
            made.settle();
            self.keep(name, made);
        }
        if self.generation == Some(set.generation()) {
            return;
        }
        self.pipelines.clear();
        self.pending.clear();
        for (name, state) in set.status() {
            let made = match (state, set.shader(&name)) {
                (ShaderState::FellBack(e), _) => Made::Failed(e),
                (_, Some(c)) if c.kind == ShaderKind::Material => {
                    let shader = (name.as_str(), own_lines(c));
                    self.create(gpu, shader, &family_module(&c.composed))
                }
                _ => continue,
            };
            self.keep(name, made);
        }
        self.generation = Some(set.generation());
    }

    /// Files the pipelines of material `name` by where their error scope stands.
    fn keep(&mut self, name: String, made: Made<Vec<wgpu::RenderPipeline>>) {
        match made.resolved() {
            Ok(result) => drop(self.pipelines.insert(name, result)),
            Err(scope) => drop(self.pending.insert(name, scope)),
        }
    }

    /// Makes the pipelines of material `name` fail inside their error scope from now on, and the game's pipelines
    /// again.
    pub fn break_pipeline(&mut self, gpu: &Gpu, set: &ShaderSet, name: &str) {
        self.broken.push(name.to_string());
        self.generation = None;
        self.sync(gpu, set);
    }

    /// The pipelines of material `name`, one per vertex stage, created inside one validation error scope so that a
    /// driver's or browser's refusal is an error and never a panic (Fixed rule 12; on the web they stay pending
    /// until the scope resolves). The game's file is the first `own_lines` lines of `module`.
    fn create(
        &self,
        gpu: &Gpu,
        (name, own_lines): (&str, u32),
        module: &str,
    ) -> Made<Vec<wgpu::RenderPipeline>> {
        let device = &gpu.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(name),
            source: wgpu::ShaderSource::Wgsl(module.into()),
        });
        let each = STAGES.iter().map(|s| self.stage(gpu, name, &module, *s));
        let pipelines = each.collect();
        made(pipelines, name, own_lines, scope, &module)
    }

    /// The pipeline of one vertex stage of material `name` from `module`.
    fn stage(
        &self,
        gpu: &Gpu,
        name: &str,
        module: &wgpu::ShaderModule,
        (vs, stride, attributes): (&str, u64, &[wgpu::VertexAttribute]),
    ) -> wgpu::RenderPipeline {
        let device = &gpu.device;
        let params = wgpu::vertex_attr_array![5 => Float32x4];
        let step_mode = wgpu::VertexStepMode::Instance;
        // The atlas families also read each instance's colour word (`Frame::sprite_colors`) from slot 2 and its flash
        // word (`Frame::sprite_flashes`) from slot 3.
        let words = [6, 7].map(crate::pipeline::color_word_attribute);
        let word = |i: usize| {
            (vs != "ln_target_vs").then(|| crate::pipeline::color_word_layout(&words[i]))
        };
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: stride,
                step_mode,
                attributes,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: 16,
                step_mode,
                attributes: &params,
            }),
            word(0),
            word(1),
        ];
        let target = wgpu::ColorTargetState {
            format: OFFSCREEN_FORMAT,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(name),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(if self.broken.iter().any(|b| b == name) {
                    "ln_family_refused"
                } else {
                    "ln_family_fs"
                }),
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

    /// What a renderer draws the material batches of `frame` with: of the first `MAX_MATERIALS` materials it uses,
    /// those that have pipelines, each with its parameter group, and the frame block's inputs (`virtual_px`, output
    /// pixels per virtual pixel). Any further material is noted in `dropped`, and its items draw plainly.
    pub fn shade(
        &mut self,
        gpu: &Gpu,
        frame: &Frame,
        (game, virtual_px): (&GameFrame, f32),
        extra: &mut dyn FnMut(TextureRef) -> Option<wgpu::TextureView>,
    ) -> Shade {
        let mut used: Vec<MaterialId> = Vec::new();
        for b in &frame.batches {
            if let Pipe::Material { material, .. } = b.pipe
                && !used.contains(&material)
            {
                used.push(material);
            }
        }
        for m in used.split_off(MAX_MATERIALS.min(used.len())) {
            if !self.dropped.contains(&m) {
                self.dropped.push(m);
            }
        }
        let mut materials = Vec::new();
        for m in used {
            let pipelines = match self.pipelines.get(m.name()) {
                Some(Ok(pipelines)) => pipelines,
                // Drawn plainly until the browser answers, with nothing to report yet.
                None if self.pending.contains_key(m.name()) => continue,
                found => {
                    let message = format!("no material shader named `{}` is registered", m.name());
                    let unknown =
                        || ShaderError::new(m.name(), ShaderErrorKind::Unknown, None, message);
                    let error = found.and_then(|f| f.clone().err());
                    self.fallbacks.push(error.unwrap_or_else(unknown));
                    match self.error.as_ref().and_then(Made::ready) {
                        Some(error) if self.show_errors => error,
                        _ => continue,
                    }
                }
            };
            let (values, textures) = game
                .plan
                .params(m)
                .map_or(([[Fx::ZERO; 4]; 4], [None; 2]), |p| *p);
            let params = uniform(gpu, &param_block(&values));
            // An unset slot, or one naming a target not drawn yet this frame or a sprite frame that cannot be
            // found, reads transparent black, as a post pass's does.
            let [e0, e1] = textures.map(|t| {
                t.and_then(&mut *extra)
                    .unwrap_or_else(|| self.blank.clone())
            });
            let s = wgpu::BindingResource::Sampler(&self.sampler);
            let resources = vec![
                params.as_entire_binding(),
                wgpu::BindingResource::TextureView(&e0),
                s.clone(),
                wgpu::BindingResource::TextureView(&e1),
                s,
            ];
            let group = bind(gpu, &self.groups[1], resources);
            materials.push((m, pipelines.clone(), group));
        }
        Shade {
            materials,
            groups: [self.groups[0].clone(), self.groups[2].clone()],
            white: self.white.clone(),
            frame: (game.tick, game.tick_rate, game.alpha, virtual_px),
        }
    }
}

/// What a renderer draws one job's material batches with (`Materials::shade`).
#[derive(Clone)]
pub struct Shade {
    materials: Vec<(MaterialId, Vec<wgpu::RenderPipeline>, wgpu::BindGroup)>,
    /// The source group's layout and the camera group's.
    groups: [wgpu::BindGroupLayout; 2],
    /// The source of a fill.
    pub white: wgpu::TextureView,
    /// Tick, tick rate, interpolation fraction and output height.
    frame: (u32, u32, f32, f32),
}

impl Shade {
    /// The pipeline and parameter group drawing `family` with `material`, when it has one.
    pub fn find(
        &self,
        material: MaterialId,
        family: Family,
    ) -> Option<(&wgpu::RenderPipeline, &wgpu::BindGroup)> {
        let (_, pipelines, group) = self.materials.iter().find(|m| m.0 == material)?;
        Some((pipelines.get(stage(family))?, group))
    }

    /// The source group of a draw into `area` (`[x, y, w, h]`) sampling `view` with `sampler`; `premultiplied`
    /// when the source already holds premultiplied colour.
    pub fn source(
        &self,
        gpu: &Gpu,
        area: [u32; 4],
        (view, sampler): (&wgpu::TextureView, &wgpu::Sampler),
        premultiplied: bool,
    ) -> wgpu::BindGroup {
        let (tick, rate, alpha, virtual_px) = self.frame;
        let block = frame_uniforms_px(tick, rate, alpha, [area[2], area[3]], virtual_px);
        let frame = uniform(gpu, bytemuck::bytes_of(&block));
        let place = [
            area[0] as f32,
            area[1] as f32,
            f32::from(u8::from(premultiplied)),
            0.0,
        ];
        let draw = uniform(gpu, bytemuck::bytes_of(&place));
        let resources = vec![
            frame.as_entire_binding(),
            wgpu::BindingResource::TextureView(view),
            wgpu::BindingResource::Sampler(sampler),
            draw.as_entire_binding(),
        ];
        bind(gpu, &self.groups[0], resources)
    }

    /// The camera group of the renderer's camera block `buffer`.
    pub fn camera(&self, gpu: &Gpu, buffer: &wgpu::Buffer) -> wgpu::BindGroup {
        bind(gpu, &self.groups[1], vec![buffer.as_entire_binding()])
    }
}

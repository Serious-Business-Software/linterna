//! Material pipelines (render contract, the WGSL ABI and Fixed rules 10 and 12). Each material shader a game
//! registers is composed with the engine's family entry points (`shader/families.wgsl`) and made into one pipeline
//! per vertex stage it draws with. A material that has no pipeline draws its items plainly.

use crate::frame::Family;
use crate::gpu::Gpu;
use crate::pipeline::OFFSCREEN_FORMAT;
use crate::shader::{ShaderError, ShaderErrorKind, ShaderSet, ShaderState};
use game::render::ShaderKind;
use std::collections::BTreeMap;

const FAMILIES: &str = include_str!("shader/families.wgsl");

/// The module a material's pipelines are made from: its composed module (`shader::check`) followed by the family
/// entry points, which `ln_sprite` and the frame block serve for every family.
pub fn family_module(composed: &str) -> String {
    format!("{composed}\n{FAMILIES}")
}

/// The vertex stages, by `stage`: their entry points, instance strides and instance attributes. Each instance's
/// four parameters follow at location 5 from a second buffer.
const STAGES: [(&str, u64, &[wgpu::VertexAttribute]); 1] = [(
    "ln_atlas_vs",
    28,
    &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Uint32x2, 3 => Uint32],
)];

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
    /// The game's material shaders by name: a pipeline per vertex stage, or why there are none.
    pub pipelines: BTreeMap<String, Result<Vec<wgpu::RenderPipeline>, ShaderError>>,
    generation: Option<u64>,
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
        Materials {
            groups,
            layout,
            pipelines: BTreeMap::new(),
            generation: None,
        }
    }

    /// Makes the pipelines of every material shader of `set` that passed its checks, once per generation of the
    /// set; a shader that fell back keeps its error.
    pub fn sync(&mut self, gpu: &Gpu, set: &ShaderSet) {
        if self.generation == Some(set.generation()) {
            return;
        }
        self.pipelines.clear();
        for (name, state) in set.status() {
            let made = match (state, set.shader(&name)) {
                (ShaderState::FellBack(e), _) => Err(e),
                (_, Some(c)) if c.kind == ShaderKind::Material => {
                    let module = family_module(&c.composed);
                    let each = STAGES.iter().map(|s| self.create(gpu, &name, &module, *s));
                    each.collect()
                }
                _ => continue,
            };
            self.pipelines.insert(name, made);
        }
        self.generation = Some(set.generation());
    }

    /// One pipeline of material `name`, created inside a validation error scope so that a driver's refusal is an
    /// error and never a panic (Fixed rule 12). On the web the scope resolves later (R-5); here it is taken as passed.
    fn create(
        &self,
        gpu: &Gpu,
        name: &str,
        module: &str,
        (vs, stride, attributes): (&str, u64, &[wgpu::VertexAttribute]),
    ) -> Result<wgpu::RenderPipeline, ShaderError> {
        let device = &gpu.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(name),
            source: wgpu::ShaderSource::Wgsl(module.into()),
        });
        let params = wgpu::vertex_attr_array![5 => Float32x4];
        let step_mode = wgpu::VertexStepMode::Instance;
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
        ];
        let target = wgpu::ColorTargetState {
            format: OFFSCREEN_FORMAT,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(name),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("ln_family_fs"),
                compilation_options: Default::default(),
                targets: &[Some(target)],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let error = scope.pop();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(e) = pollster::block_on(error) {
            let text = e.to_string();
            let lines = text.lines().map(str::trim);
            let skip = |l: &&str| l.is_empty() || *l == "Validation Error" || *l == "Caused by:";
            let message = lines.filter(|l| !skip(l)).collect::<Vec<_>>().join(": ");
            let kind = ShaderErrorKind::Pipeline;
            return Err(ShaderError::new(name, kind, None, message));
        }
        #[cfg(target_arch = "wasm32")]
        drop(error);
        Ok(pipeline)
    }
}

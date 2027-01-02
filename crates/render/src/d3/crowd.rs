//! Instance adjacent opaque parts without changing the order of equal-depth fragments.
//! Vertex storage aliases the two existing uploads. The fragment uniform is the first
//! draw's material, so the other instances must agree on all material parameters.
use super::{
    DRAW_STRIDE, DrawUniform3d, Renderer3d, SKIN_VERTEX_FORMATS, SKIN_WGSL, SkinnedJob,
    compact_skin_vertex_layout,
    lit::{self, Of},
    make_surface_pipeline,
};
use crate::gpu::Gpu;
use wgpu::{BufferUsages, ShaderStages};

pub(super) fn usage(gpu: &Gpu) -> BufferUsages {
    let mut usage = BufferUsages::UNIFORM | BufferUsages::COPY_DST;
    if gpu.device.limits().max_storage_buffers_per_shader_stage >= 2
        && gpu
            .adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::VERTEX_STORAGE)
    {
        usage |= BufferUsages::STORAGE;
    }
    usage
}

type Pipes = [[wgpu::RenderPipeline; 2]; 2];
#[derive(Default)]
pub(super) struct Crowd {
    // Only the first job in each run needs the length.
    pub runs: Vec<u32>,
    pub group: Option<wgpu::BindGroup>,
    layout: Option<wgpu::BindGroupLayout>,
    pub pipes: [Option<Pipes>; 2],
}

fn shader(lit: bool) -> String {
    let mut text = if lit {
        lit::derive(Of::Skins, SKIN_WGSL)
    } else {
        SKIN_WGSL.to_owned()
    };
    lit::swap(
        Of::Skins,
        &mut text,
        "@group(1) @binding(1) var<uniform> skin: SkinUniform;",
        r#"
struct Instance { data: DrawUniform, spare: array<vec4<f32>, 2>, indices: vec4<u32> }
@group(1) @binding(1) var<storage, read> palettes: array<SkinUniform>;
@group(1) @binding(2) var<storage, read> instances: array<Instance>;
var<private> palette_index: u32;
"#,
    );
    text = text.replace("skin.bones[", "palettes[palette_index].bones[");
    lit::swap(
        Of::Skins,
        &mut text,
        "fn vs_main(v: VsIn) -> VsOut {",
        r#"fn vs_main(v: VsIn, @builtin(instance_index) i: u32) -> VsOut {
    palette_index = instances[i].indices.x;
    let actor = instances[i].data;"#,
    );
    let start = text.find("fn vs_main(").expect("skin vertex entry");
    let end = start + text[start..].find("\n}").expect("vertex body");
    let body = text[start..end]
        .replace("draw.model", "actor.model")
        .replace("draw.normal_cols", "actor.normal_cols");
    text.replace_range(start..end, &body);
    text
}

fn compatible(a: &SkinnedJob, b: &SkinnedJob, draws: &[DrawUniform3d]) -> bool {
    let material = |i: u32| {
        let d = &draws[i as usize];
        [
            d.base_color,
            d.emissive,
            d.params,
            d.uv_mat,
            d.uv_off,
            d.tex_flags,
        ]
    };
    a.draw_idx + 1 == b.draw_idx
        && a.mesh == b.mesh
        && a.submesh == b.submesh
        && a.mat == b.mat
        && a.lod_idx == b.lod_idx
        && a.dbl == b.dbl
        && b.morph_key.is_none()
        && material(a.draw_idx) == material(b.draw_idx)
}

impl Renderer3d {
    /// Disable batching for comparisons with the single-instance path.
    pub fn set_skin_instancing(&mut self, enabled: bool) {
        self.views.separate_skins = !enabled;
    }

    pub(super) fn prepare_crowd(
        &mut self,
        gpu: &Gpu,
        jobs: &[SkinnedJob],
        draws: &mut [DrawUniform3d],
    ) {
        #[cfg(feature = "crowd-profile")]
        crate::crowd_profile::record(|c| {
            let limit = gpu.device.limits().max_storage_buffer_binding_size;
            let fallback = self.views.separate_skins
                || self.skin_pipes.as_ref().is_none_or(|s| {
                    !s.skin_buf.usage().contains(BufferUsages::STORAGE)
                        || s.skin_buf.size() > limit
                        || self.draw_buf.size() > limit
                });
            for pair in jobs.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                let why = if fallback {
                    0
                } else if self.subsurface.has(a.draw_idx) || self.subsurface.has(b.draw_idx) {
                    1
                } else if a.morph_key.is_some() || b.morph_key.is_some() {
                    2
                } else if a.draw_idx + 1 != b.draw_idx {
                    3
                } else if a.mesh != b.mesh || a.submesh != b.submesh {
                    4
                } else if a.lod_idx != b.lod_idx {
                    5
                } else if !compatible(a, b, draws) {
                    6
                } else {
                    continue;
                };
                c.breaks[why] += 1;
            }
        });
        let Some(sp) = self.skin_pipes.as_mut() else {
            return;
        };
        let crowd = &mut sp.crowd;
        crowd.runs.clear();
        let limit = gpu.device.limits().max_storage_buffer_binding_size;
        if self.views.separate_skins
            || jobs.len() < 2
            || !sp.skin_buf.usage().contains(BufferUsages::STORAGE)
            || sp.skin_buf.size() > limit
            || self.draw_buf.size() > limit
        {
            return;
        }
        let mut i = 0;
        while i < jobs.len() {
            let start = i;
            i += 1;
            let first = jobs[start];
            if first.morph_key.is_some() || self.subsurface.has(first.draw_idx) {
                continue;
            }
            while i < jobs.len()
                && !self.subsurface.has(jobs[i].draw_idx)
                && compatible(&jobs[i - 1], &jobs[i], draws)
            {
                i += 1;
            }
            if i - start < 2 {
                continue;
            }
            // An empty packed LOD contributes no command to the original tally.
            if let super::ModelKey::Packed(id) = first.mesh
                && self
                    .model_cache
                    .get(id)
                    .and_then(|m| super::lod_draw_range(&m.submeshes[first.submesh], first.lod_idx))
                    .is_none()
            {
                continue;
            }
            crowd.runs.resize(start + 1, 1);
            crowd.runs[start] = (i - start) as u32;
            self.views.stats.draws -= (i - start - 1) as u32;
            for job in &jobs[start..i] {
                draws[job.draw_idx as usize]._pad[2][0] = f32::from_bits(job.skin_idx);
            }
        }
        if crowd.runs.is_empty() {
            return;
        }
        let dev = &gpu.device;
        let layout = crowd.layout.get_or_insert_with(|| {
            let entry = |binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: if binding == 0 {
                    ShaderStages::VERTEX_FRAGMENT
                } else {
                    ShaderStages::VERTEX
                },
                ty: wgpu::BindingType::Buffer {
                    ty: if binding == 0 {
                        wgpu::BufferBindingType::Uniform
                    } else {
                        wgpu::BufferBindingType::Storage { read_only: true }
                    },
                    has_dynamic_offset: binding == 0,
                    min_binding_size: None,
                },
                count: None,
            };
            dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("crowd"),
                entries: &[entry(0), entry(1), entry(2)],
            })
        });
        crowd.group.get_or_insert_with(|| {
            let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
            let material = wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &self.draw_buf,
                offset: 0,
                size: std::num::NonZeroU64::new(DRAW_STRIDE),
            });
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("crowd"),
                layout,
                entries: &[
                    entry(0, material),
                    entry(1, sp.skin_buf.as_entire_binding()),
                    entry(2, self.draw_buf.as_entire_binding()),
                ],
            })
        });
        let lit = self.lighting.active.is_some();
        crowd.pipes[usize::from(lit)].get_or_insert_with(|| {
            let frame = if lit {
                self.lighting.layout.as_ref().expect("active lighting")
            } else {
                &self.frame_layout
            };
            let materials = &self
                .model_pipes
                .as_ref()
                .expect("skin materials")
                .mat_layout;
            let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("crowd"),
                bind_group_layouts: &[
                    Some(frame),
                    Some(layout),
                    Some(&self.shadow_layout),
                    Some(materials),
                ],
                immediate_size: 0,
            });
            let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("crowd"),
                source: wgpu::ShaderSource::Wgsl(shader(lit).into()),
            });
            let fs = if lit { "fs_near" } else { "fs_main" };
            [Some(wgpu::Face::Back), None].map(|cull| {
                SKIN_VERTEX_FORMATS.map(|format| {
                    make_surface_pipeline(
                        dev,
                        &pl,
                        (&module, fs),
                        self.hdr_format,
                        cull,
                        false,
                        compact_skin_vertex_layout(format).expect("skin format"),
                    )
                })
            })
        });
    }
}

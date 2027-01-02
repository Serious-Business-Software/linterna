//! Parts with bones that come after each other in the list and differ only in their place and pose are drawn with one
//! call. Their order stays, so the same one is in front where two are as far away. The vertex shader reads their places and
//! bones from the buffers of the ordinary draws, as storage. The fragment shader reads the numbers of the first one, so
//! all that it reads must be the same for all of them.

use super::lit::{self, Of};
use super::models::{compact_skin_vertex_layout, lod_draw_range};
use super::pipelines::{DRAW_STRIDE, DrawUniform3d, Renderer3d, make_surface_pipeline};
use super::skin::{SKIN_VERTEX_FORMATS, SKIN_WGSL, SkinnedJob};
use crate::gpu::Gpu;
use wgpu::{BindingType, Buffer, BufferBindingType, BufferUsages, ShaderStages};

/// How the buffers of draws and bones are used. Where a vertex shader cannot read storage, as in WebGL2, every part is
/// drawn by itself.
pub(super) fn usage(gpu: &Gpu) -> BufferUsages {
    let usage = BufferUsages::UNIFORM | BufferUsages::COPY_DST;
    let flags = gpu.adapter.get_downlevel_capabilities().flags;
    if gpu.device.limits().max_storage_buffers_per_shader_stage >= 2
        && flags.contains(wgpu::DownlevelFlags::VERTEX_STORAGE)
    {
        return usage | BufferUsages::STORAGE;
    }
    usage
}

#[derive(Default)]
pub(super) struct Crowd {
    /// For the first part of each run, how many there are in it. Parts past the end are by themselves.
    runs: Vec<u32>,
    /// Goes when one of the buffers is replaced.
    pub group: Option<wgpu::BindGroup>,
    layout: Option<wgpu::BindGroupLayout>,
    /// Without and with the lighting passes, each that leaves out back faces and that does not, for each vertex format.
    pipes: [Option<[[wgpu::RenderPipeline; 2]; 2]>; 2],
}

impl Crowd {
    /// How many parts to draw at once from this one on.
    pub fn run(&self, at: usize) -> u32 {
        self.runs.get(at).copied().unwrap_or(1)
    }
}

/// The ordinary shader, where the vertex shader takes the numbers of its own instance.
fn shader(lit: bool) -> String {
    let mut text = if lit {
        lit::derive(Of::Skins, SKIN_WGSL)
    } else {
        SKIN_WGSL.to_owned()
    };
    let changes = [
        (
            "@group(1) @binding(1) var<uniform> skin: SkinUniform;",
            "struct Actor { draw: DrawUniform, spare: array<vec4<f32>, 2>, bones: vec4<u32> }
@group(1) @binding(1) var<storage, read> poses: array<SkinUniform>;
@group(1) @binding(2) var<storage, read> actors: array<Actor>;
var<private> own: u32;",
        ),
        (
            "fn vs_main(v: VsIn) -> VsOut {",
            "fn vs_main(v: VsIn, @builtin(instance_index) instance: u32) -> VsOut {
    own = instance;",
        ),
    ];
    for (from, to) in changes {
        lit::swap(Of::Skins, &mut text, from, to);
    }
    let text = text.replace("skin.bones[", "poses[actors[own].bones.x].bones[");
    let text = text.replace("draw.model", "actors[own].draw.model");
    text.replace("draw.normal_cols", "actors[own].draw.normal_cols")
}

/// Whether all but the place and the pose of two parts is the same, and the second is listed right after the first.
fn alike(a: &SkinnedJob, b: &SkinnedJob, draws: &[DrawUniform3d]) -> bool {
    let look = |job: &SkinnedJob| {
        let d = &draws[job.draw_idx as usize];
        let colors = [d.base_color, d.emissive, d.params];
        (colors, [d.uv_mat, d.uv_off, d.tex_flags])
    };
    let part = |job: &SkinnedJob| (job.mesh, job.submesh, job.lod_idx, job.mat, job.dbl);
    a.draw_idx + 1 == b.draw_idx && part(a) == part(b) && look(a) == look(b)
}

impl Renderer3d {
    /// Draws every part with bones by itself while off, which changes no pixel. For tests and measurements.
    pub fn set_skin_instancing(&mut self, on: bool) {
        self.views.separate_skins = !on;
    }

    /// Finds the runs among the solid parts with bones of a camera, and makes what they are drawn with.
    pub(super) fn prepare_crowd(
        &mut self,
        gpu: &Gpu,
        jobs: &[SkinnedJob],
        draws: &mut [DrawUniform3d],
    ) {
        let Some(skins) = &mut self.skin_pipes else {
            return;
        };
        skins.crowd.runs.clear();
        let limit = gpu.device.limits().max_storage_buffer_binding_size;
        let can = |b: &Buffer| b.usage().contains(BufferUsages::STORAGE) && b.size() <= limit;
        if self.views.separate_skins || !can(&skins.skin_buf) || !can(&self.draw_buf) {
            return;
        }
        let mut runs = std::mem::take(&mut skins.crowd.runs);
        // Morphs have vertices of their own, and light inside a material has a shader of its own.
        let fits = |j: &SkinnedJob| j.morph_key.is_none() && !self.subsurface.has(j.draw_idx);
        let mut at = 0;
        while at < jobs.len() {
            let pairs = jobs[at..].windows(2);
            let more =
                pairs.take_while(|p| fits(&p[0]) && fits(&p[1]) && alike(&p[0], &p[1], draws));
            let more = more.count();
            let first = &jobs[at];
            let part = || {
                lod_draw_range(
                    &self.uploaded(first.mesh)?.submeshes[first.submesh],
                    first.lod_idx,
                )
            };
            // A part without triangles is not drawn and was not counted.
            if more > 0 && part().is_some() {
                runs.resize(at + 1, 1);
                runs[at] = more as u32 + 1;
                self.views.stats.draws -= more as u32;
                for job in &jobs[at..=at + more] {
                    draws[job.draw_idx as usize]._pad[2][0] = f32::from_bits(job.skin_idx);
                }
            }
            at += more + 1;
        }
        let any = !runs.is_empty();
        self.skin_pipes.as_mut().expect("just seen").crowd.runs = runs;
        if any {
            self.ensure_crowd(&gpu.device);
        }
    }

    fn ensure_crowd(&mut self, dev: &wgpu::Device) {
        let (Some(skins), Some(models)) = (&mut self.skin_pipes, &self.model_pipes) else {
            return;
        };
        let crowd = &mut skins.crowd;
        let layout = crowd.layout.get_or_insert_with(|| {
            let storage = BufferBindingType::Storage { read_only: true };
            let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
                binding,
                visibility,
                ty: BindingType::Buffer {
                    ty,
                    has_dynamic_offset: binding == 0,
                    min_binding_size: None,
                },
                count: None,
            };
            dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("d3_crowd"),
                entries: &[
                    entry(0, ShaderStages::VERTEX_FRAGMENT, BufferBindingType::Uniform),
                    entry(1, ShaderStages::VERTEX, storage),
                    entry(2, ShaderStages::VERTEX, storage),
                ],
            })
        });
        crowd.group.get_or_insert_with(|| {
            let first = wgpu::BufferBinding {
                buffer: &self.draw_buf,
                offset: 0,
                size: std::num::NonZeroU64::new(DRAW_STRIDE),
            };
            let all = [
                wgpu::BindingResource::Buffer(first),
                skins.skin_buf.as_entire_binding(),
                self.draw_buf.as_entire_binding(),
            ];
            let entry = |(binding, resource)| wgpu::BindGroupEntry { binding, resource };
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("d3_crowd"),
                layout,
                entries: &(0..).zip(all).map(entry).collect::<Vec<_>>(),
            })
        });
        let lit = self.lighting.active.is_some();
        crowd.pipes[usize::from(lit)].get_or_insert_with(|| {
            let (frame, fragment) = match &self.lighting.layout {
                Some(frame) if lit => (frame, "fs_near"),
                _ => (&self.frame_layout, "fs_main"),
            };
            let layouts = [frame, layout, &self.shadow_layout, &models.mat_layout].map(Some);
            let layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("d3_crowd"),
                bind_group_layouts: &layouts,
                immediate_size: 0,
            });
            let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("d3_crowd"),
                source: wgpu::ShaderSource::Wgsl(shader(lit).into()),
            });
            let pipe = |cull, format| {
                let from = compact_skin_vertex_layout(format).expect("a format with bones");
                let shader = (&module, fragment);
                make_surface_pipeline(dev, &layout, shader, self.hdr_format, cull, false, from)
            };
            [Some(wgpu::Face::Back), None].map(|cull| SKIN_VERTEX_FORMATS.map(|f| pipe(cull, f)))
        });
    }

    /// Sets the pipeline and the bindings for a run that starts with this part, of vertex format `format`.
    pub(super) fn set_crowd(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        first: &SkinnedJob,
        format: usize,
    ) {
        let crowd = self.skin_pipes.as_ref().map(|s| &s.crowd);
        let crowd = crowd.expect("a run needs bones");
        let pipes = &crowd.pipes[usize::from(self.lighting.active.is_some())];
        let pipes = pipes.as_ref().expect("prepared with the run");
        pass.set_pipeline(&pipes[usize::from(first.dbl)][format]);
        pass.set_bind_group(1, &crowd.group, &[first.draw_idx * DRAW_STRIDE as u32]);
    }
}

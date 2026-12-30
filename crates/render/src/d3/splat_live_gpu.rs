//! The shader and pipelines for clouds of splats that take the light of a scene or follow bones, and the textures that
//! only those have. A game without such a cloud makes none of this.

use super::splat_gpu::{SPLATS_3D_WGSL, group_of, layout_of, pipeline};
use assets3d::{SPLATS_IN_BLOCK, SplatExtras3d, SplatFacing3d};
use std::sync::OnceLock;

const LIVE_WGSL: &str = include_str!("splats_live.wgsl");

/// What a glossy cloud takes from the shader of models, so that a change to how a material shines reaches both.
const SHARED: [&str; 3] = ["eval_light", "sample_env_sky", "eval_ibl_spec"];

/// The text of one function of a shader, which ends with the first brace that starts a line.
fn function<'a>(shader: &'a str, name: &str) -> &'a str {
    let start = shader.find(&format!("fn {name}("));
    let text = start.map(|at| &shader[at..]);
    let whole = text.and_then(|t| Some(&t[..t.find("\n}\n")? + 3]));
    whole.unwrap_or_else(|| panic!("the shader of models has no `{name}`"))
}

/// The shader of plain clouds with light and bones put in, so that a change to how a splat looks reaches both.
pub fn splats_live_wgsl() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| {
        let swaps = [
            (
                "points: array<vec4<f32>, 32>",
                "point_pos: array<vec4<f32>, 8>, point_color: array<vec4<f32>, 8>, spot_dir: array<vec4<f32>, 8>, spot_extra: array<vec4<f32>, 8>",
            ),
            ("id: vec4<f32> }", "id: vec4<f32>, look: vec4<f32>, gloss: vec4<f32> }"),
            (
                "let m = mat3x3<f32>(cloud.model[0].xyz, cloud.model[1].xyz, cloud.model[2].xyz);",
                "let bent = bend(id);
    let m = mat3x3<f32>(cloud.model[0].xyz, cloud.model[1].xyz, cloud.model[2].xyz) * mat3x3<f32>(bent[0].xyz, bent[1].xyz, bent[2].xyz);
    turned = m;",
            ),
            (
                "(cloud.model * vec4<f32>(local, 1.0)).xyz",
                "(cloud.model * (bent * vec4<f32>(local, 1.0))).xyz",
            ),
            (
                "let rgb = mix(linear(s.color.rgb) * cloud.tint.rgb,",
                "if (e.clip.z > e.clip.w) { return VsOut(e.clip, e.q, vec4<f32>(0.0)); }
    let rgb = mix(linear(s.color.rgb) * cloud.tint.rgb * light_on(id, s) + shine,",
            ),
        ];
        let mut text = SPLATS_3D_WGSL.to_owned();
        for (from, to) in swaps {
            let found = text.matches(from).count();
            assert!(found == 1, "the splat shader has {found} of the 1 places with `{from}`");
            text = text.replace(from, to);
        }
        text += LIVE_WGSL;
        SHARED.iter().for_each(|name| text += function(super::PBR_TEXTURED_WGSL, name));
        text
    })
}

pub struct LiveSplatGpu {
    shader: wgpu::ShaderModule,
    /// With the shadow map, for pictures, and without.
    layouts: [wgpu::PipelineLayout; 2],
    cloud_layout: wgpu::BindGroupLayout,
}

impl LiveSplatGpu {
    /// `layouts` are those of the camera and lights, of a draw, and of the shadow map. `source` is [`splats_live_wgsl`] or
    /// made from it.
    pub fn new(
        device: &wgpu::Device,
        [frame, draw, shadow]: [&wgpu::BindGroupLayout; 3],
        source: &str,
    ) -> LiveSplatGpu {
        let cloud_layout = layout_of(device, 3);
        let layout = |groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("d3_live_splats"),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let all = [frame, draw, &cloud_layout, shadow].map(Some);
        LiveSplatGpu {
            shader: device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("d3_live_splats"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            }),
            layouts: [layout(&all), layout(&all[..3])],
            cloud_layout,
        }
    }

    /// A cloud for bind group 2: its splats, what else is known of them, and its bones.
    pub fn group(
        &self,
        device: &wgpu::Device,
        textures: [&wgpu::TextureView; 3],
    ) -> wgpu::BindGroup {
        group_of(device, &self.cloud_layout, &textures)
    }

    /// The same as [`SplatGpu::picture`](super::splat_gpu::SplatGpu::picture), and so are the next two.
    pub fn picture(
        &self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        pipeline::picture(device, (&self.layouts[0], &self.shader), format)
    }

    pub fn shadow(&self, device: &wgpu::Device) -> wgpu::RenderPipeline {
        pipeline::shadow(device, (&self.layouts[1], &self.shader))
    }

    pub fn diagnostic(&self, device: &wgpu::Device) -> wgpu::RenderPipeline {
        pipeline::diagnostic(device, (&self.layouts[1], &self.shader))
    }
}

/// What is known of each splat besides itself, at the same places as in the texture of splats.
pub fn extra_texels(extras: &SplatExtras3d) -> Vec<[u32; 4]> {
    let block = |(b, facings): (usize, &[SplatFacing3d])| {
        std::array::from_fn::<_, { SPLATS_IN_BLOCK + 1 }, _>(|n| {
            let Some(facing) = n.checked_sub(1).and_then(|n| facings.get(n)) else {
                return [0; 4];
            };
            let i = b * SPLATS_IN_BLOCK + n - 1;
            let bones = extras.skin.as_ref().and_then(|s| s.splats.get(i));
            let [joints, weights] = bones.map_or([0; 2], |b| b.words());
            let shine = extras.shines.get(i).map_or(0, |s| s.word());
            [facing.word(), joints, weights, shine]
        })
    };
    let blocks = extras.facings.chunks(SPLATS_IN_BLOCK).enumerate();
    blocks.flat_map(block).collect()
}

//! Light that goes into the surface of a model and comes out nearby, such as in skin (`assets3d::Subsurface3d`). Only
//! the parts with such a material are drawn with these shaders, which are made from the text of the others. So every
//! other part keeps its shader, and a change to how a material looks reaches both.

use super::lighting::{Sides, Solids, sides};
use super::lit::{Of, derive, swap};
use super::models::{ALL_VERTEX_FORMATS, compact_model_vertex_layout, compact_skin_vertex_layout};
use super::skin::SKIN_VERTEX_FORMATS;
use super::{DrawUniform3d, Renderer3d};
use crate::gpu::Gpu;
use assets3d::Subsurface3d;
use game::render::Detail;
use wgpu::BindGroupLayout;

const SUBSURFACE_WGSL: &str = include_str!("subsurface.wgsl");
const LAMPS_WGSL: &str = include_str!("subsurface_lamps.wgsl");

/// What materials that light goes into have drawn and made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubsurfaceStats3d {
    /// The parts of models drawn with such a material in the last picture, of all its cameras.
    pub parts: usize,
    /// They stay once they are made. 0 in a program that never drew such a material.
    pub pipelines: usize,
}

/// In how many places on the way to a light the shadow map is looked up, to tell how thick a part is. With 0 light goes
/// into a surface but not through to the other side. The numbers to change after measuring a phone.
pub fn subsurface_lookups(detail: Detail, reduced: bool) -> u32 {
    match detail {
        _ if reduced => 0,
        Detail::Full => 12,
        Detail::High => 8,
        Detail::Medium | Detail::Low => 0,
    }
}

/// The shader of models or skinned models for a material that light goes into, in a scene with more light or not.
pub fn subsurface_wgsl(of: Of, more_light: bool) -> String {
    let mut text = match more_light {
        true => derive(of, of.source()),
        false => of.source().to_owned(),
    };
    let lit = "albedo, f0, rough, metal, toon);";
    let sun = "lit = lit + eval_light(n, v, dl, env.dir_hemi[1].rgb * env.dir_hemi[1].w * shadow_vis(in.world_pos, n, dl), ";
    let sun_inside = "let seen = shadow_vis(in.world_pos, n, dl);
        lit = lit + inside_light(n, v, dl, env.dir_hemi[1].rgb * env.dir_hemi[1].w, seen, sun_inside(in.world_pos, dl, seen), ";
    let lamp = "lit = lit + eval_light(n, v, l, lc.rgb * lc.w * att, ";
    let lamp_inside = match more_light {
        true => {
            "let seen = lamp_seen(one, in.world_pos, n);
        lit = lit + inside_light(n, v, l, lc.rgb * lc.w * att, seen, lamp_inside(one, in.world_pos, l, seen), "
        }
        false => {
            "lit = lit + inside_light(n, v, l, lc.rgb * lc.w * att, 1.0, vec3<f32>(0.0), "
        }
    };
    let bumps = "n = normalize(t * nt.x + (cross(n, t) * in.tan_w) * nt.y + n * nt.z);";
    let texel = "let ns = textureSample(n_tex, mat_samp, in.uv);";
    let swaps = [
        (
            "uv_off: vec4<f32>, tex_flags: vec4<f32>,",
            "uv_off: vec4<f32>, tex_flags: vec4<f32>, inside: vec4<f32>, inside_tint: vec4<f32>,",
        ),
        (
            texel,
            &format!("{texel}\n    let blur = soften(in.world_pos, in.uv);"),
        ),
        (
            bumps,
            &format!(
                "soft_n = normalize(t * blur.x + (cross(n, t) * in.tan_w) * blur.y + n * blur.z);\n        {bumps}"
            ),
        ),
        (
            "var n = normalize(select(-in.world_n, in.world_n, front));",
            "var n = normalize(select(-in.world_n, in.world_n, front));\n    soft_n = n;",
        ),
        (&format!("{sun}{lit}"), &format!("{sun_inside}{lit}")),
        (&format!("{lamp}{lit}"), &format!("{lamp_inside}{lit}")),
        ("albedo * ao * select(", "albedo * inside_ao(ao) * select("),
    ];
    for (from, to) in swaps {
        swap(of, &mut text, from, to);
    }
    if more_light {
        let taken = "let one = lamp_light(light_at(found.at), in.world_pos, n);";
        swap(of, &mut text, taken, "let one = light_at(found.at);");
        text.push_str(LAMPS_WGSL);
    }
    text + SUBSURFACE_WGSL
}

/// Which of the free places of the uniform has how deep red, green and blue get and how much of them gets through, and
/// which has the colour of what gets through and the number of lookups.
const INSIDE: usize = 0;
const TINT: usize = 1;

fn goes_in(d: &DrawUniform3d) -> bool {
    d._pad[INSIDE][3] > 0.0
}

/// How far into the material a little over a third of red, green and blue light gets, in units of the world.
pub fn subsurface_depths(material: &Subsurface3d) -> [f32; 3] {
    let distance = material.distance as f32 / 1e6;
    // White would go in without end, and black not at all.
    let left = |c: u16| (f32::from(c) / 65_535.0).clamp(1e-4, 0.99);
    material.color.map(|c| distance / -left(c).ln())
}

/// Adds the material to what its shader reads.
pub(super) fn into_uniform(to: &mut DrawUniform3d, material: &Subsurface3d) {
    let share = |v: u16| f32::from(v) / 65_535.0;
    let [r, g, b] = subsurface_depths(material);
    let [tr, tg, tb] = material.tint.map(share);
    to._pad[INSIDE] = [r, g, b, share(material.through)];
    to._pad[TINT] = [tr, tg, tb, 0.0];
}

/// The pipelines for one of the two kinds of scenes.
#[derive(Default)]
struct Pipes {
    models: Option<Sides<4>>,
    skins: Option<Sides<2>>,
}

#[derive(Default)]
pub(super) struct Subsurface {
    plain: Pipes,
    more_light: Pipes,
    /// For each draw of the picture whether it has such a material. Empty when none has.
    drawn: Vec<bool>,
    parts: usize,
}

impl Subsurface {
    fn pipes(&self, more_light: bool) -> &Pipes {
        match more_light {
            true => &self.more_light,
            false => &self.plain,
        }
    }

    pub fn has(&self, draw_idx: u32) -> bool {
        self.drawn.get(draw_idx as usize).is_some_and(|&d| d)
    }
}

impl Renderer3d {
    pub fn subsurface_stats(&self) -> SubsurfaceStats3d {
        let s = &self.subsurface;
        let count =
            |p: &Pipes| 8 * usize::from(p.models.is_some()) + 4 * usize::from(p.skins.is_some());
        SubsurfaceStats3d {
            parts: s.parts,
            pipelines: count(&s.plain) + count(&s.more_light),
        }
    }

    pub(super) fn begin_subsurface(&mut self) {
        self.subsurface.parts = 0;
    }

    /// Notes which draws have such a material and makes the pipelines for them.
    pub(super) fn prepare_subsurface(
        &mut self,
        gpu: &Gpu,
        draws: &mut [DrawUniform3d],
        solids: &Solids<'_>,
        reduced: bool,
    ) {
        self.subsurface.drawn.clear();
        if !draws.iter().any(goes_in) {
            return;
        }
        let lookups = subsurface_lookups(self.detail, reduced) as f32;
        for d in draws.iter_mut().filter(|d| goes_in(d)) {
            d._pad[TINT][3] = lookups;
        }
        let drawn = draws.iter().map(goes_in);
        self.subsurface.drawn.extend(drawn);
        let s = &self.subsurface;
        let models = solids.meshes.iter().filter(|j| s.has(j.draw_idx)).count();
        let skins = solids.skins.iter().filter(|j| s.has(j.draw_idx)).count();
        self.subsurface.parts += models + skins;
        let more_light = self.lighting.active.is_some();
        let made = self.subsurface.pipes(more_light);
        let (new_models, new_skins) = (
            models > 0 && made.models.is_none(),
            skins > 0 && made.skins.is_none(),
        );
        let frame = match more_light {
            true => self.lighting.layout.as_ref(),
            false => Some(&self.frame_layout),
        };
        let (Some(frame), Some(materials)) = (frame, &self.model_pipes) else {
            return;
        };
        let make = |of, draw| {
            self.subsurface_parts(
                gpu,
                of,
                [frame, draw, &self.shadow_layout, &materials.mat_layout],
            )
        };
        let models = new_models.then(|| {
            let (layout, shader, entry) = make(Of::Models, &self.draw_layout);
            let formats = ALL_VERTEX_FORMATS.map(compact_model_vertex_layout);
            sides(
                gpu,
                (&layout, &shader),
                entry,
                self.hdr_format,
                false,
                &formats,
            )
        });
        let skins = self.skin_pipes.as_ref().filter(|_| new_skins).map(|skins| {
            let (layout, shader, entry) = make(Of::Skins, &skins.skin_draw_layout);
            let format = |f| compact_skin_vertex_layout(f).expect("a format with bones");
            let formats = SKIN_VERTEX_FORMATS.map(format);
            sides(
                gpu,
                (&layout, &shader),
                entry,
                self.hdr_format,
                false,
                &formats,
            )
        });
        let made = match more_light {
            true => &mut self.subsurface.more_light,
            false => &mut self.subsurface.plain,
        };
        made.models = made.models.take().or(models);
        made.skins = made.skins.take().or(skins);
    }

    fn subsurface_parts(
        &self,
        gpu: &Gpu,
        of: Of,
        layouts: [&BindGroupLayout; 4],
    ) -> (wgpu::PipelineLayout, wgpu::ShaderModule, &'static str) {
        let more_light = self.lighting.active.is_some();
        let layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("d3_subsurface"),
                bind_group_layouts: &layouts.map(Some),
                immediate_size: 0,
            });
        let shader = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("d3_subsurface"),
                source: wgpu::ShaderSource::Wgsl(subsurface_wgsl(of, more_light).into()),
            });
        let entry = if more_light { "fs_near" } else { "fs_main" };
        (layout, shader, entry)
    }

    /// The pipelines for models and skinned models whose material light goes into, once they are made.
    pub(super) fn subsurface_models(&self) -> Option<[&[wgpu::RenderPipeline; 4]; 2]> {
        let pipes = self.subsurface.pipes(self.lighting.active.is_some());
        pipes.models.as_ref().map(|p| p.each_ref())
    }

    pub(super) fn subsurface_skins(&self) -> Option<[&[wgpu::RenderPipeline; 2]; 2]> {
        let pipes = self.subsurface.pipes(self.lighting.active.is_some());
        pipes.skins.as_ref().map(|p| p.each_ref())
    }
}

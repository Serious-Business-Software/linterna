//! Light that goes into the surface of a model and comes out nearby, such as in skin (`assets3d::Subsurface3d`). Only
//! the parts with such a material are drawn with these shaders, which are made from the text of the others. So every
//! other part keeps its shader, and a change to how a material looks reaches both.

use super::lit::{Of, derive, swap};
use game::render::Detail;

const SUBSURFACE_WGSL: &str = include_str!("subsurface.wgsl");
const LAMPS_WGSL: &str = include_str!("subsurface_lamps.wgsl");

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

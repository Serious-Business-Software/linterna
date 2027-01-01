//! The shaders for scenes with more light (`game::d3::Lighting3d`), made from the text of the ordinary ones. So a scene
//! without it keeps its shaders as they are, and a change to how a material looks reaches both.

use super::{BILLBOARD_3D_WGSL, PBR_TEXTURED_WGSL, SHADERS_3D_WGSL, SKIN_WGSL};

/// What a shader draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// Primitives and terrain.
    Shapes,
    Models,
    Skins,
    Billboards,
    Particles,
    /// Clouds of splats that take light.
    Splats,
}

impl Of {
    /// The shader for a scene without more light.
    pub fn source(self) -> &'static str {
        match self {
            Of::Shapes => SHADERS_3D_WGSL,
            Of::Models => PBR_TEXTURED_WGSL,
            Of::Skins => SKIN_WGSL,
            Of::Billboards => BILLBOARD_3D_WGSL,
            Of::Particles => super::particles::PARTICLES_3D_WGSL,
            Of::Splats => super::splat_live_gpu::splats_live_wgsl(),
        }
    }

    fn is_surface(self) -> bool {
        matches!(self, Of::Shapes | Of::Models | Of::Skins)
    }
}

const CELLS_WGSL: &str = include_str!("cells.wgsl");
const LAMPS_WGSL: &str = include_str!("lamps.wgsl");
const NEAR_WGSL: &str = include_str!("near.wgsl");
const NEAR_LIGHT_WGSL: &str = include_str!("near_light.wgsl");
const SURFACE_WGSL: &str = include_str!("surface.wgsl");

/// The shader of the passes that find the light between near surfaces, from a survey of them.
pub fn near_light_wgsl() -> String {
    [NEAR_WGSL, NEAR_LIGHT_WGSL].concat()
}

/// Swaps one text for another where it stands exactly once, and otherwise stops with its name. `d3_lit_shaders` in the
/// tests derives every shader, so this does not happen in a game.
pub(super) fn swap(of: Of, text: &mut String, from: &str, to: &str) {
    let found = text.matches(from).count();
    assert!(
        found == 1,
        "the shader of {of:?} has {found} of the 1 places with `{from}`"
    );
    *text = text.replace(from, to);
}

const SHADOWS: &str = "fn lamp_light(light: Light, at: vec3<f32>, n: vec3<f32>) -> Light {
    return lamp_lit(light, at, n, 0.0);
}
";
/// The square of a billboard in a lamp's map is turned to the lamp, and would cut through the one in the picture. The way
/// to the lamp leaves an upright one at its side, or sooner over its upper or lower edge, past which a lookup
/// can still touch it for a texel and a half.
const BILLBOARD_SHADOWS: &str =
    "fn lamp_light(light: Light, at: vec3<f32>, n: vec3<f32>) -> Light {
    let own = draw.normal_cols[2].w;
    let to = light.point_pos.xyz - at;
    let far = max(length(to), 1e-4);
    let l = to / far;
    let level = max(length(l.xz), 1e-4);
    let side = -own / level;
    let touch = 1.5 * lamp_faces.all[u32(max(light.spot_extra.z, 1.0)) - 1u].texel.x * far / level;
    let edge = max(abs(draw.model[1].y) + touch + sign(l.y) * (draw.model[3].y - at.y), 0.0) / max(abs(l.y), 1e-4);
    return lamp_lit(light, at, n, select(own, min(side, edge), own < 0.0));
}
";
/// A splat has no side to step off from, so it goes toward the light. Clouds are in no map, so it has no shadow of its own
/// to get out of.
const SPLAT_SHADOWS: &str = "fn lamp_light(light: Light, s: Splat) -> Light {
    let to = light.point_pos.xyz - s.at;
    return lamp_lit(light, s.at, to / max(length(to), 1e-4), 0.0);
}
";

/// The shader of `of` for a scene with more light, made from its ordinary `source`. Those of surfaces have three
/// fragment entry points: `fs_lit` with all lights, `fs_near` with the light between surfaces too, and `fs_survey`.
pub fn derive(of: Of, source: &str) -> String {
    let mut text = source.to_owned();
    let at = match of {
        Of::Billboards => "in.wp",
        Of::Particles | Of::Splats => "at",
        _ => "in.world_pos",
    };
    // A light of a list is taken through its shadows here and nowhere else.
    let (taken, shadows) = match of {
        Of::Splats => ("s", SPLAT_SHADOWS),
        Of::Billboards => ("in.wp, n", BILLBOARD_SHADOWS),
        _ => (&*format!("{at}, n"), SHADOWS),
    };
    let each = format!(
        "for (var found = first_light({at}); found.at < 128u; found = next_light(found)) {{ let one = lamp_light(light_at(found.at), {taken});"
    );
    let every = "for (var i: u32 = 0u; i < 8u; i = i + 1u) {";
    swap(of, &mut text, every, &each);
    let last = "if (f32(i) >= env.dir_hemi[3].w) { break; }";
    swap(of, &mut text, last, "");
    for field in ["point_pos", "point_color", "spot_dir", "spot_extra"] {
        text = text.replace(&format!("env.{field}[i]"), &format!("one.{field}"));
    }
    if of.is_surface() {
        see_near(of, &mut text);
    }
    for part in [NEAR_WGSL, CELLS_WGSL, LAMPS_WGSL, shadows] {
        text.push_str(part);
    }
    text
}

/// Lets a surface take light from near ones, and hand out its own.
fn see_near(of: Of, text: &mut String) {
    let (gloss_from, ambient, metal, front) = match of {
        Of::Shapes => (
            "albedo / 3.14159265 + spec)",
            "env.dir_hemi[2].rgb * env.dir_hemi[2].w;",
            "clamp(draw.params.y, 0.0, 1.0);",
            ["", ""],
        ),
        _ => (
            "(ndf * g * fres) / max(4.0 * ndv * ndl, 1e-4))",
            "env.dir_hemi[2].rgb * env.dir_hemi[2].w * ao;",
            "clamp(draw.params.y * metal_ch, 0.0, 1.0);",
            [", @builtin(front_facing) front: bool", ", front"],
        ),
    };
    let without = |s: &str, end: &str| s.strip_suffix(end).unwrap_or(s).to_owned();
    let end = if of == Of::Shapes { ";" } else { " * ao;" };
    let open = without(ambient, end);
    let inside = without(gloss_from, ")");
    let metal_part = without(metal, ";");
    let [declared, passed] = front;
    let [entry, plain] = [
        format!("@fragment\nfn fs_main(in: VsOut{declared}) -> @location(0) vec4<f32> {{"),
        format!(
            "fn surface(in: VsOut{}) -> vec4<f32> {{",
            declared.replace("@builtin(front_facing) ", "")
        ),
    ];
    let swaps = [
        (entry.as_str(), plain),
        (
            "let amb = hemi * env.dir_hemi[2].w * albedo",
            "let amb = (hemi * env.dir_hemi[2].w * near.a + near.rgb) * albedo".to_owned(),
        ),
        (ambient, format!("({open} * near.a + near.rgb){end}")),
        ("+ ibl +", "+ ibl * (near.a * gloss) +".to_owned()),
        (gloss_from, format!("{inside} * gloss)")),
        ("vec3<f32>(rim)", "vec3<f32>(rim * gloss)".to_owned()),
        ("0.35, pow(", "0.35 * gloss, pow(".to_owned()),
        (metal, format!("{metal_part} * gloss;")),
        (
            "if (dens <= 0.0) { return rgb; }",
            "if (dens <= 0.0 || survey) { return rgb; }".to_owned(),
        ),
    ];
    for (from, to) in swaps {
        swap(of, text, from, &to);
    }
    text.push_str(SURFACE_WGSL);
    text.push_str(&format!(
        "@fragment
fn fs_lit(in: VsOut{declared}) -> @location(0) vec4<f32> {{ return surface(in{passed}); }}
@fragment
fn fs_near(in: VsOut{declared}) -> @location(0) vec4<f32> {{
    near = near_at(in.world_pos, in.world_n);
    return surface(in{passed});
}}
@fragment
fn fs_survey(in: VsOut{declared}) -> @location(0) vec4<u32> {{
    survey = true;
    gloss = 0.0;
    return surveyed(in.world_pos, in.world_n, surface(in{passed}).rgb);
}}
"
    ));
}

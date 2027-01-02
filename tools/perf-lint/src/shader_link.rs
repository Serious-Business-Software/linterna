//! Resolve engine fragments for analysis. Dependencies are always appended so
//! source offsets stay relative to the fragment being checked. Only include the
//! declarations it needs, without modifying its own code or generating variants.
use naga::front::wgsl::parse_str;
const VIS: &str = include_str!("../../../crates/render/src/d3/visibility.wgsl");
const MODEL: &str = include_str!("../../../crates/render/src/d3/pbr_textured.wgsl");
const NEAR: &str = include_str!("../../../crates/render/src/d3/near.wgsl");
const CELLS: &str = include_str!("../../../crates/render/src/d3/cells.wgsl");
const LAMPS: &str = include_str!("../../../crates/render/src/d3/lamps.wgsl");
const SUB: &str = include_str!("../../../crates/render/src/d3/subsurface.wgsl");
const FRAME: &str = include_str!("../../../crates/render/src/shader/frame.wgsl");
const POST: &str = include_str!("../../../crates/render/src/shader/post.wgsl");
const MATERIAL: &str = include_str!("../../../crates/render/src/shader/material.wgsl");
const FLASH: &str = include_str!("../../../crates/samples/shaders/flash.wgsl");
const VIGNETTE: &str = include_str!("../../../crates/render/src/post/vignette.wgsl");
const SOLVER: &str = include_str!("../../../crates/render/src/grain_solver.wgsl");

// Same field additions and shared functions as d3/splat_live_gpu.rs. The
// original splat entry points need no rewrites to resolve the live fragment.
fn splats() -> Result<String, String> {
    let mut body=include_str!("../../../crates/render/src/d3/splats.wgsl")
        .replace("points: array<vec4<f32>, 32>", "point_pos: array<vec4<f32>, 8>, point_color: array<vec4<f32>, 8>, spot_dir: array<vec4<f32>, 8>, spot_extra: array<vec4<f32>, 8>")
        .replace("id: vec4<f32> }","id: vec4<f32>, look: vec4<f32>, gloss: vec4<f32> }");
    for name in ["eval_light", "sample_env_sky", "eval_ibl_spec"] {
        let text = MODEL
            .find(&format!("fn {name}("))
            .map(|i| &MODEL[i..])
            .and_then(|s| Some(&s[..s.find("\n}\n")? + 3]))
            .ok_or_else(|| format!("cannot resolve shared splat helper {name}"))?;
        body.push_str(text);
    }
    Ok(body)
}

// Read the actual straight-line field, including any future edits to its functions.
fn direct() -> Result<String, String> {
    let file = syn::parse_file(include_str!("../../../crates/render/src/granular.rs"))
        .map_err(|e| e.to_string())?;
    for item in file.items {
        if let syn::Item::Const(c) = item
            && c.ident == "DIRECT"
            && let syn::Expr::Lit(l) = *c.expr
            && let syn::Lit::Str(s) = l.lit
        {
            return Ok(s.value());
        }
    }
    Err("granular.rs is missing the DIRECT field".into())
}

pub(super) fn parse(path: &str, src: &str) -> Result<naga::Module, String> {
    let error = match parse_str(src) {
        Ok(m) => return Ok(m),
        Err(err) => err,
    };
    let tail = match path.rsplit('/').next().unwrap_or("") {
        "cells.wgsl" => [NEAR, MODEL, VIS].join("\n"),
        "lamps.wgsl" => [NEAR, CELLS, MODEL, VIS].join("\n"),
        "near_light.wgsl" => NEAR.to_owned(),
        "surface.wgsl" => [NEAR, MODEL, VIS].join("\n"),
        "visibility.wgsl" => MODEL.to_owned(),
        "subsurface.wgsl" | "subsurface_lamps.wgsl" => {
            let model = MODEL.replace(
                "tex_flags: vec4<f32>,",
                "tex_flags: vec4<f32>, inside: vec4<f32>, inside_tint: vec4<f32>,",
            );
            let sub = if path.ends_with("subsurface_lamps.wgsl") {
                SUB
            } else {
                ""
            };
            [&model, VIS, NEAR, CELLS, LAMPS, sub].join("\n")
        }
        "splats_live.wgsl" => splats()?,
        "grain_solver.wgsl" => direct()?,
        "grain_splat.wgsl" => format!("{SOLVER}\n{}", direct()?),
        // Exercise the framework halves with shipped example entry functions.
        "material.wgsl" => [FRAME, FLASH].join("\n"),
        "families.wgsl" => [FRAME, MATERIAL, FLASH].join("\n"),
        "post.wgsl" => [FRAME, VIGNETTE].join("\n"),
        _ if src.contains("fn post(") => [FRAME, POST].join("\n"),
        _ if src.contains("fn material(") => [FRAME, MATERIAL].join("\n"),
        _ if src.contains("shadow_vis(") => VIS.to_owned(),
        _ => return Err(error.to_string()),
    };
    parse_str(&format!("{src}\n{tail}")).map_err(|e| e.to_string())
}

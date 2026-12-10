//! The material item families (render contract, WGSL ABI): a checked material followed by the engine's family entry
//! points is one module that validates without capabilities, translates to GLSL ES 3.00 for WebGL (each entry point),
//! MSL 2.1 and SPIR-V 1.0, passes at most 8 inter-stage locations from each vertex stage, and samples only at an
//! explicit level, like the rest of the engine's shaders (conformance test 13).

use game::render::ShaderKind;
use naga::back::{glsl, msl, spv};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Binding, ShaderStage, TypeInner};
use render::material::family_module;
use render::shader::check;

/// Reaches every public material helper.
const MATERIAL: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    \
     return ln_sprite(i) + ln_sprite_at(i, i.uv) + ln_param(0u) + ln_extra0(i.uv) + ln_extra1(i.frag_px) * ln_frame.time + i.custom;\n}\n";

fn module() -> (String, naga::Module) {
    let checked = check(ShaderKind::Material, "every", MATERIAL).unwrap();
    let source = family_module(&checked.composed);
    assert!(source.starts_with(&checked.composed));
    let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{e}"));
    (source, module)
}

#[test]
fn the_family_module_translates_to_every_target() {
    let (_, module) = module();
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let names: Vec<&str> = module
        .entry_points
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    for name in ["ln_atlas_vs", "ln_family_fs"] {
        assert!(names.contains(&name), "{names:?}");
    }
    let version = glsl::Version::Embedded {
        version: 300,
        is_webgl: true,
    };
    let options = glsl::Options {
        version,
        ..glsl::Options::default()
    };
    for ep in &module.entry_points {
        let pipeline = glsl::PipelineOptions {
            shader_stage: ep.stage,
            entry_point: ep.name.clone(),
            multiview: None,
        };
        let mut out = String::new();
        let written = glsl::Writer::new(
            &mut out,
            &module,
            &info,
            &options,
            &pipeline,
            Default::default(),
        )
        .and_then(|mut w| w.write());
        written.unwrap_or_else(|e| panic!("{}: {e}", ep.name));
    }
    let options = msl::Options {
        lang_version: (2, 1),
        ..msl::Options::default()
    };
    msl::write_string(&module, &info, &options, &msl::PipelineOptions::default()).unwrap();
    let options = spv::Options {
        lang_version: (1, 0),
        ..spv::Options::default()
    };
    spv::write_vec(&module, &info, &options, None).unwrap();
}

#[test]
fn every_vertex_stage_passes_at_most_eight_locations() {
    let (_, module) = module();
    let vertex = module
        .entry_points
        .iter()
        .filter(|e| e.stage == ShaderStage::Vertex);
    for ep in vertex {
        let ty = ep.function.result.as_ref().unwrap().ty;
        let TypeInner::Struct { members, .. } = &module.types[ty].inner else {
            panic!("{}: not a struct", ep.name)
        };
        let locations = members
            .iter()
            .filter(|m| matches!(m.binding, Some(Binding::Location { .. })))
            .count();
        assert!((1..=8).contains(&locations), "{}: {locations}", ep.name);
    }
}

#[test]
fn the_families_sample_only_at_an_explicit_level_and_avoid_denied_built_ins() {
    let (source, _) = module();
    let checked = check(ShaderKind::Material, "every", MATERIAL).unwrap();
    let families = &source[checked.composed.len()..];
    for word in [
        "textureSample(",
        "textureSampleBias(",
        "textureSampleGrad(",
        "textureSampleCompare(",
        "textureNumLayers(",
        "textureNumLevels(",
        "unpack4x8unorm(",
        "pack4x8unorm(",
    ] {
        assert!(!families.contains(word), "{word}");
    }
}

//! Conformance test 13 of the render contract: the engine's own WGSL, the prelude and the entry points of each kind,
//! passes `check` and translates to GLSL ES 3.00, MSL 2.1 and SPIR-V 1.0; its entry points pass at most 8
//! inter-stage locations, and every helper samples at an explicit level. R-4 extends this to the built-in passes in
//! a file of its own.

use game::render::ShaderKind;
use naga::back::{glsl, msl, spv};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Binding, ShaderStage, TypeInner};
use render::shader::{check, compose};

/// Shaders that reach every public helper, so nothing in the prelude is left out of the translations.
const SHADERS: [(ShaderKind, &str); 2] = [
    (
        ShaderKind::Material,
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    \
         return ln_sprite(i) + ln_sprite_at(i, i.uv) + ln_param(0u) + ln_extra0(i.uv) + ln_extra1(i.frag_px) * ln_frame.time;\n}\n",
    ),
    (
        ShaderKind::Post,
        "fn post(i: LnPostIn) -> vec4<f32> {\n    \
         return ln_source(i.uv) + ln_source_px(vec2<i32>(i.px)) + ln_param(1u) + ln_extra0(i.uv) + ln_extra1(i.uv) * ln_frame.time;\n}\n",
    ),
];

#[test]
fn the_prelude_and_entry_points_translate_to_every_target() {
    for (kind, src) in SHADERS {
        let checked = check(kind, "engine", src).unwrap();
        assert_eq!(checked.composed, compose(kind, src));
        let module = naga::front::wgsl::parse_str(&checked.composed).unwrap();
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap();
        let stages: Vec<ShaderStage> = module.entry_points.iter().map(|e| e.stage).collect();
        assert_eq!(
            stages,
            [ShaderStage::Vertex, ShaderStage::Fragment],
            "{kind:?}"
        );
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
            written.unwrap_or_else(|e| panic!("{kind:?} {}: {e}", ep.name));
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
}

#[test]
fn entry_points_pass_at_most_eight_locations() {
    for (kind, src) in SHADERS {
        let module =
            naga::front::wgsl::parse_str(&check(kind, "engine", src).unwrap().composed).unwrap();
        let vertex = module
            .entry_points
            .iter()
            .find(|e| e.stage == ShaderStage::Vertex)
            .unwrap();
        let ty = vertex.function.result.as_ref().unwrap().ty;
        let TypeInner::Struct { members, .. } = &module.types[ty].inner else {
            panic!("{kind:?}: not a struct")
        };
        let locations = members
            .iter()
            .filter(|m| matches!(m.binding, Some(Binding::Location { .. })))
            .count();
        assert!((1..=8).contains(&locations), "{kind:?}: {locations}");
    }
}

#[test]
fn every_helper_samples_at_an_explicit_level() {
    for (kind, src) in SHADERS {
        let composed = compose(kind, src);
        let engine = &composed[src.len()..];
        assert!(engine.contains("textureSampleLevel("), "{kind:?}");
        for implicit in [
            "textureSample(",
            "textureSampleBias(",
            "textureSampleGrad(",
            "textureSampleCompare(",
        ] {
            assert!(!engine.contains(implicit), "{kind:?}: {implicit}");
        }
    }
}

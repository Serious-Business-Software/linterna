//! Conformance test 13 of the render contract, extended by R-4: every built-in post pass (`render::post::SHADERS`)
//! passes `check` as a post shader and its composed module translates to GLSL ES 3.00 for WebGL (each entry point),
//! MSL 2.1 and SPIR-V 1.0, like the prelude and entry points in `engine_shaders_pass_the_portable_profile.rs`.

use game::render::ShaderKind;
use naga::back::{glsl, msl, spv};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use render::post::SHADERS;
use render::shader::check;

#[test]
fn every_builtin_pass_passes_check_and_translates_to_every_target() {
    assert_eq!(
        SHADERS.len(),
        9,
        "vignette, pixelate, chromatic, grade, LUT, CRT and bloom's three"
    );
    for source in SHADERS {
        assert_eq!(source.kind, ShaderKind::Post, "{}", source.name);
        let checked = check(source.kind, source.name, source.wgsl)
            .unwrap_or_else(|e| panic!("{}: {e}", source.name));
        let module = naga::front::wgsl::parse_str(&checked.composed).unwrap();
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap();
        let version = glsl::Version::Embedded {
            version: 300,
            is_webgl: true,
        };
        let options = glsl::Options {
            version,
            ..glsl::Options::default()
        };
        assert_eq!(module.entry_points.len(), 2, "{}", source.name);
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
            written.unwrap_or_else(|e| panic!("{} {}: {e}", source.name, ep.name));
        }
        let options = msl::Options {
            lang_version: (2, 1),
            ..msl::Options::default()
        };
        msl::write_string(&module, &info, &options, &msl::PipelineOptions::default())
            .unwrap_or_else(|e| panic!("{} MSL: {e}", source.name));
        let options = spv::Options {
            lang_version: (1, 0),
            ..spv::Options::default()
        };
        spv::write_vec(&module, &info, &options, None)
            .unwrap_or_else(|e| panic!("{} SPIR-V: {e}", source.name));
    }
}

//! Conformance test 36 of the render contract: wgpu's GL backend, asked for OpenGL ES 3.0 (`Gles3MinorVersion::
//! Version0`, through EGL and llvmpipe on Linux), makes the pipelines of every engine shader and of games' accepted
//! shaders, and records whether the context really compiles as ES 3.00. Only a machine with a GL adapter can run it,
//! so it skips itself, saying why, wherever wgpu finds none (this Mac has no EGL).

use game::render::{PostPass, PostStage, Quality, RenderPlan, ShaderSource};
use game::{Color, DrawList, View};
use render::compose::{Composer, GameFrame};
use render::gpu::{Gpu, gles_version};
use render::pipeline::OFFSCREEN_FORMAT;
use render::pool::slot;
use render::shader::ShaderState;

const SHADERS: &[ShaderSource] = &[
    ShaderSource::material(
        "flash",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let s = ln_sprite(i);\n    return vec4<f32>(mix(s.rgb, vec3<f32>(s.a), ln_param(0).x), s.a);\n}\n",
    ),
    ShaderSource::post(
        "blur",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    var c = vec4<f32>(0.0);\n    for (var k = -2; k <= 2; k++) {\n        c += ln_source(i.uv + vec2<f32>(f32(k), 0.0) * ln_frame.texel);\n    }\n    return c / 5.0;\n}\n",
    ),
];

#[test]
fn gl_version_strings_name_their_language() {
    assert_eq!(gles_version("OpenGL ES 3.0 Mesa 24.0.5"), Some((3, 0)));
    assert_eq!(
        gles_version("OpenGL ES 3.2 Mesa 24.0.5 (llvmpipe)"),
        Some((3, 2))
    );
    assert_eq!(gles_version("4.5 (Core Profile) Mesa"), None);
    assert_eq!(gles_version(""), None);
}

#[test]
fn gles_backend_compiles_the_portable_set() {
    let gpu = match Gpu::new_gles() {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("gles_backend_compiles_the_portable_set: no GL adapter here, skipped: {e:#}");
            return;
        }
    };
    let info = gpu.adapter.get_info();
    println!("adapter: {} ({})", gpu.adapter_summary(), info.driver_info);
    println!("context language: {:?}", gles_version(&info.driver_info));
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, SHADERS, Some(Quality::Reduced));
    let mut plan = RenderPlan::default();
    for pass in render::bench::every_builtin() {
        plan.post(PostStage::World, pass);
    }
    plan.post(
        PostStage::Final,
        PostPass::Custom {
            shader: "blur",
            params: Default::default(),
            textures: [None; 2],
        },
    );
    let list = DrawList::default();
    let view = View {
        center: game::WorldPos::from_units(fixed::Fx::ZERO, fixed::Fx::ZERO),
        half_height: fixed::Fx::from_int(9),
    };
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Dim), 255, 30, 60);
    let out = slot(&gpu, [320, 180]);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    let report = composer.draw(&gpu, &mut enc, &out.view, [320, 180], &frame);
    gpu.queue.submit([enc.finish()]);
    assert!(report.fallbacks.is_empty(), "{:?}", report.fallbacks);
    let mut states = composer.engine_status(&gpu);
    states.extend(composer.status());
    for (name, state) in states {
        assert_eq!(state, ShaderState::Ready, "{name}");
    }
}

//! Conformance test 27 (render contract, R-4): a post pass that cannot run is the identity. A chain holding a custom
//! pass whose shader is unknown, fails the rules, fails to parse, or whose pipeline the device refuses (forced by the
//! composer's test hook inside the error scope) draws exactly what the chain without it draws, with no panic and one
//! report naming the shader and the kind of failure, as the error table says.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, PostPass, PostStage, RenderPlan, ShaderSource};
use game::{Color, DrawItem, DrawList, Rgba, View};
use render::compose::{Composer, FrameReport, GameFrame};
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use render::readback::{Readback, RgbaImage};
use render::shader::ShaderState;

const SIZE: [u32; 2] = [96, 54];

const SHADERS: &[ShaderSource] = &[
    ShaderSource::post(
        "darken",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    let c = ln_source(i.uv);\n    return vec4<f32>(c.rgb * ln_param(0u).x, c.a);\n}\n",
    ),
    ShaderSource::post(
        "bound",
        "@group(2) @binding(0) var<uniform> x: f32;\nfn post(i: LnPostIn) -> vec4<f32> {\n    return vec4<f32>(x);\n}\n",
    ),
    ShaderSource::post(
        "garbled",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    return ln_source(i.uv) +;\n}\n",
    ),
    ShaderSource::post(
        "refused",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    return vec4<f32>(1.0, 0.0, 1.0, 1.0);\n}\n",
    ),
];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

fn scene() -> DrawList {
    let mut list = DrawList::default();
    let rect = |x, y, hx: i32, hy: i32, color| DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
        color,
    };
    list.push(1, false, rect(0, 0, 12, 6, Color::Gray));
    list.push(2, false, rect(-6, -2, 3, 2, Color::Red));
    list.push(3, false, rect(5, 3, 4, 2, Color::Cyan));
    list
}

fn custom(shader: &'static str) -> PostPass {
    let mut params = [[Fx::ZERO; 4]; 4];
    params[0][0] = Fx::ratio(1, 2);
    PostPass::Custom {
        shader,
        params,
        textures: [None, None],
    }
}

fn vignette() -> PostPass {
    PostPass::Vignette {
        strength: 200,
        radius: Fx::ratio(1, 2),
        color: Rgba::new(0, 0, 40, 255),
    }
}

fn draw(gpu: &Gpu, composer: &mut Composer, passes: &[PostPass]) -> (RgbaImage, FrameReport) {
    let list = scene();
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()));
    for pass in passes {
        plan.post(PostStage::Final, pass.clone());
    }
    let frame = GameFrame::still(&list, &plan, view(), Some(Color::Dim), 255, 30, 60);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let output = texture.create_view(&Default::default());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let report = composer.draw(gpu, &mut encoder, &output, SIZE, &frame);
    let readback = Readback::new(gpu, SIZE);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    (readback.finish(gpu).unwrap(), report)
}

#[test]
fn a_failing_custom_pass_is_the_identity_and_reports_once() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, SHADERS, None);
    composer.force_pipeline_error(&gpu, "refused");
    let good = [custom("darken"), vignette()];
    let (expected, report) = draw(&gpu, &mut composer, &good);
    assert!(report.fallbacks.is_empty(), "{:?}", report.fallbacks);
    let (plain, _) = draw(&gpu, &mut composer, &[]);
    assert_ne!(expected, plain, "the good chain changes the frame");
    let cases = [
        ("missing", "unknown"),
        ("bound", "rules"),
        ("garbled", "parse"),
        ("refused", "pipeline"),
    ];
    for (name, kind) in cases {
        let bad = [custom("darken"), custom(name), vignette(), custom(name)];
        for _ in 0..2 {
            let (image, report) = draw(&gpu, &mut composer, &bad);
            assert!(image == expected, "{name}: the chain without it");
            assert_eq!(report.fallbacks.len(), 1, "{name}: {:?}", report.fallbacks);
            let text = &report.fallbacks[0];
            let named = text.starts_with(&format!("shaders/{name}.wgsl"));
            assert!(
                named && text.contains(&format!(": {kind}: ")),
                "{name}: {text}"
            );
        }
    }
}

/// The state `status` reports for `name`, as text.
fn report_kind(composer: &Composer, name: &str) -> String {
    let status = composer.status();
    let state = status.iter().find(|s| s.0 == name).map(|s| s.1.clone());
    match state {
        Some(ShaderState::FellBack(e)) => e.to_string(),
        other => format!("{other:?}"),
    }
}

#[test]
fn a_refused_pipeline_shows_in_the_status() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, SHADERS, None);
    assert_eq!(report_kind(&composer, "refused"), "Some(Ready)");
    composer.force_pipeline_error(&gpu, "refused");
    assert!(report_kind(&composer, "refused").starts_with("shaders/refused.wgsl: pipeline: "));
    assert_eq!(report_kind(&composer, "darken"), "Some(Ready)");
    assert!(report_kind(&composer, "bound").contains(": rules: "));
}

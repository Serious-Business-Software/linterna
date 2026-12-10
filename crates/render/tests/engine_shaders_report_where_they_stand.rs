//! Fixed rule 12 and the error behavior of the render contract: `Composer::engine_status` makes every built-in post
//! pipeline and says where each stands (on the web, pending until its error scope resolves), material pipelines
//! pass through the same scopes, and what the composer prints goes to stderr here and, on the web only, to
//! `take_messages` for the browser console.

use game::render::{MaterialId, MaterialUse, RenderPlan, ShaderSource};
use game::{Color, DrawList, View};
use render::compose::{Composer, GameFrame};
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use render::pool::slot;
use render::shader::ShaderState;

const SHADERS: &[ShaderSource] = &[
    ShaderSource::material(
        "tint",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) * i.custom;\n}\n",
    ),
    ShaderSource::material(
        "refused",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n",
    ),
];

#[test]
fn every_builtin_post_pipeline_is_ready_here() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, SHADERS, None);
    let status = composer.engine_status(&gpu);
    let names: Vec<&str> = status.iter().map(|s| s.0.as_str()).collect();
    let mut expected: Vec<&str> = render::post::ALL_SHADERS.iter().map(|s| s.name).collect();
    expected.push("builtin-copy");
    expected.sort();
    assert_eq!(names, expected);
    for (name, state) in &status {
        assert_eq!(*state, ShaderState::Ready, "{name}");
    }
}

#[test]
fn a_refused_material_falls_back_and_prints_to_stderr_here() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, SHADERS, None);
    composer.force_pipeline_error(&gpu, "refused");
    let status = composer.status();
    assert_eq!(status[0].0, "refused");
    assert!(
        matches!(&status[0].1, ShaderState::FellBack(e) if e.to_string().contains(": pipeline: "))
    );
    assert_eq!(status[1], ("tint".to_string(), ShaderState::Ready));
    let mut list = DrawList::default();
    let sprite = game::DrawItem::Rect {
        center: game::WorldPos::from_units(fixed::Fx::ZERO, fixed::Fx::ZERO),
        half: fixed::Vec2Fx::new(fixed::Fx::from_int(1), fixed::Fx::from_int(1)),
        color: Color::White,
    };
    let m = MaterialUse::new(MaterialId::new("unknown"), [fixed::Fx::ZERO; 4]);
    list.push_material(game::Space::World, 1, false, sprite, m);
    let plan = RenderPlan::default();
    let frame = GameFrame::still(
        &list,
        &plan,
        View {
            center: game::WorldPos::from_units(fixed::Fx::ZERO, fixed::Fx::ZERO),
            half_height: fixed::Fx::from_int(9),
        },
        Some(Color::Dim),
        255,
        1,
        60,
    );
    let out = slot(&gpu, [64, 36]);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    let report = composer.draw(&gpu, &mut enc, &out.view, [64, 36], &frame);
    gpu.queue.submit([enc.finish()]);
    assert_eq!(report.warnings.len(), 1, "{report:?}");
    assert!(
        composer.take_messages().is_empty(),
        "printed to stderr, not kept"
    );
}

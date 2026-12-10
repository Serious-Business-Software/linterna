//! Material pipelines (render contract, Fixed rule 12): every material shader of a game's set that passed its checks
//! gets its family pipelines, made inside an error scope; one that fell back keeps its error; post shaders get none;
//! and the pipelines are made again only when the set's generation changes.

use game::render::ShaderSource;
use render::frame::Family;
use render::gpu::Gpu;
use render::material::{Materials, stage};
use render::shader::{ShaderErrorKind, ShaderSet};

const GOOD: &str =
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) * i.custom;\n}\n";
const SOURCES: &[ShaderSource] = &[
    ShaderSource::material("flash", GOOD),
    ShaderSource::material(
        "broken",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return 1.0;\n}\n",
    ),
    ShaderSource::post(
        "crt",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    return ln_source(i.uv);\n}\n",
    ),
];

#[test]
fn checked_materials_get_pipelines_and_failed_ones_keep_their_error() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut set = ShaderSet::new(SOURCES);
    let mut materials = Materials::new(&gpu);
    assert!(materials.pipelines.is_empty());
    materials.sync(&gpu, &set);
    let flash = materials.pipelines["flash"].as_ref().expect("pipelines");
    assert!(stage(Family::Atlas) < flash.len());
    assert_eq!(stage(Family::Atlas), stage(Family::Fill));
    let broken = materials.pipelines["broken"].as_ref().unwrap_err();
    assert_eq!(broken.kind, ShaderErrorKind::Parse);
    assert!(!materials.pipelines.contains_key("crt"));
    // A replacement that passes makes the pipelines again; the same generation changes nothing.
    set.replace("broken", GOOD.to_string()).unwrap();
    materials.sync(&gpu, &set);
    assert!(materials.pipelines["broken"].is_ok());
    materials.pipelines.clear();
    materials.sync(&gpu, &set);
    assert!(materials.pipelines.is_empty());
}

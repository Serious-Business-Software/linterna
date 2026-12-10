//! `Play::shader_dir` turns hot reload on whenever the folder exists, like `config_file`, and `Play::quality` sets
//! the window's tier. The render contract's main names come with the prelude alone.

use linterna::game::render::Quality;
use linterna::prelude::*;
use std::path::PathBuf;

#[derive(Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct NoConfig {}

struct Flashy;

const SHADERS: &[ShaderSource] = &[ShaderSource::material(
    "flash",
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n",
)];

impl Game for Flashy {
    type Config = NoConfig;
    type State = u32;
    const NAME: &'static str = "flashy";
    const TICK_RATE: u32 = 30;

    fn init(_config: &NoConfig, _seed: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }
    fn tick(state: &mut u32, _inputs: &Inputs, _ctx: &mut TickCtx) {
        *state += 1;
    }
    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }
    fn draw(_state: &u32, _out: &mut DrawList) {}
    fn view(_state: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(5),
        }
    }
    fn render(state: &u32, plan: &mut RenderPlan) {
        let view = Flashy::view(state);
        plan.camera(
            CameraId(0),
            CameraDesc::new(view).viewport(Viewport::LEFT_HALF),
        );
        plan.target(TargetId(1), TargetDesc::new([32, 32], view));
        plan.post(PostStage::Final, PostPass::Pixelate { cell: 2 });
        let flash = MaterialId::new("flash");
        plan.material_params(flash, [[Fx::ZERO; 4]; 4], [None, None]);
        let _ = MaterialUse::new(flash, [Fx::ONE; 4]);
    }
    fn shaders() -> &'static [ShaderSource] {
        SHADERS
    }
}

#[test]
fn hot_reload_is_on_only_for_a_folder_that_exists() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("play_shader_dir");
    std::fs::create_dir_all(&dir).unwrap();
    let none = linterna::play::<Flashy>(NoConfig {});
    assert!(none.shader_watch().is_none(), "off without a folder");
    let missing = linterna::play::<Flashy>(NoConfig {}).shader_dir(dir.join("missing"));
    assert!(
        missing.shader_watch().is_none(),
        "off for a folder that is not there"
    );
    let on = linterna::play::<Flashy>(NoConfig {}).shader_dir(&dir);
    let watch = on.shader_watch().expect("on for a folder that exists");
    assert_eq!(watch.dir(), dir.as_path());
}

#[test]
fn quality_is_the_device_default_unless_set() {
    assert_eq!(linterna::play::<Flashy>(NoConfig {}).quality_tier(), None);
    let reduced = linterna::play::<Flashy>(NoConfig {}).quality(Quality::Reduced);
    assert_eq!(reduced.quality_tier(), Some(Quality::Reduced));
}

#[test]
fn the_prelude_names_build_a_plan() {
    let mut plan = RenderPlan::default();
    Flashy::render(&0, &mut plan);
    assert_eq!(plan.cameras().len(), 1);
    assert_eq!(plan.targets().len(), 1);
    assert_eq!(plan.passes(PostStage::Final).len(), 1);
    assert!(plan.params(MaterialId::new("flash")).is_some());
}

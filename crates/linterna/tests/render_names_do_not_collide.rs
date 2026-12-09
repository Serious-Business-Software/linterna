//! The render contract's names sit beside the prelude without a clash: a game can glob-import both.

use linterna::game::render::*;
use linterna::prelude::*;

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct NoConfig {}

struct Split;

impl Game for Split {
    type Config = NoConfig;
    type State = i32;
    const NAME: &'static str = "split";
    const TICK_RATE: u32 = 30;

    fn init(_config: &NoConfig, _seed: u32) -> Result<i32, ConfigError> {
        Ok(0)
    }
    fn tick(state: &mut i32, _inputs: &Inputs, _ctx: &mut TickCtx) {
        *state += 1;
    }
    fn hash(state: &i32, h: &mut StateHasher) {
        h.write_u32(*state as u32);
    }
    fn draw(_state: &i32, out: &mut DrawList) {
        let flash = MaterialUse::new(MaterialId::new("flash"), [Fx::ONE; 4]);
        let item = DrawItem::Circle {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            radius: Fx::ONE,
            color: Color::White,
        };
        out.push_material(Space::World, 1, false, item, flash);
    }
    fn view(_state: &i32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(5),
        }
    }
    fn render(state: &i32, plan: &mut RenderPlan) {
        let view = Split::view(state);
        plan.camera(
            CameraId(0),
            CameraDesc::new(view).viewport(Viewport::LEFT_HALF),
        );
        plan.camera(
            CameraId(1),
            CameraDesc::new(view).viewport(Viewport::RIGHT_HALF),
        );
        plan.target(
            TargetId(1),
            TargetDesc::new([64, 64], view).filter(Filter::Linear),
        );
        plan.post(PostStage::Final, PostPass::Pixelate { cell: 2 });
        plan.resolution(Resolution::Fixed {
            size: [320, 180],
            scale: Scale::Integer,
            hud: HudResolution::Native,
        });
        plan.quality(Quality::Reduced);
    }
    fn shaders() -> &'static [ShaderSource] {
        const S: &[ShaderSource] = &[ShaderSource::material("flash", "fn material() {}")];
        S
    }
}

#[test]
fn render_names_do_not_collide_with_the_prelude() {
    let mut session = Session::<Split>::new(NoConfig {}, 1, 10).unwrap();
    session.step(&Inputs::default());
    let mut plan = RenderPlan::default();
    Split::render(session.state(), &mut plan);
    assert_eq!(plan.cameras().len(), 2);
    assert_eq!(plan.quality_override(), Some(Quality::Reduced));
    assert_eq!(Split::shaders()[0].kind, ShaderKind::Material);
    let _: (LayerRange, TargetContent, TextureRef) = (
        LayerRange::ALL,
        TargetContent::List,
        TextureRef::Target(TargetId(1)),
    );
}

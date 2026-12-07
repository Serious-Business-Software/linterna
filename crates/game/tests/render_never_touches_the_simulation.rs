//! Conformance test 2 of the render contract: `Game::render` and `Game::shaders` never touch the simulation.

use fixed::{Fx, StateHash, WorldPos};
use game::render::{
    CameraDesc, CameraId, MaterialId, PostPass, PostStage, RenderPlan, ShaderSource, TargetDesc,
    TargetId, Viewport,
};
use game::replay::verify;
use game::session::Session;
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx, View, buttons,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::cell::Cell;

thread_local! {
    static RENDERS: Cell<u32> = const { Cell::new(0) };
}

fn renders() -> u32 {
    RENDERS.with(Cell::get)
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct PainterConfig {
    start: i32,
}

#[derive(Clone, Serialize)]
struct PainterState {
    x: i32,
    presses: u32,
}

/// A game whose plan uses every kind of entry and whose shaders all fail to parse.
struct Painter;

const BROKEN: &[ShaderSource] = &[
    ShaderSource::material("flash", "fn material( {"),
    ShaderSource::post("crt", "@group(0) @binding(0) var<uniform> x: f32;"),
];

impl Game for Painter {
    type Config = PainterConfig;
    type State = PainterState;
    const NAME: &'static str = "painter";
    const TICK_RATE: u32 = 60;

    fn init(config: &PainterConfig, _seed: u32) -> Result<PainterState, ConfigError> {
        Ok(PainterState {
            x: config.start,
            presses: 0,
        })
    }

    fn tick(state: &mut PainterState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.x += i32::from(inputs.players[0].axis[0]);
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.presses += 1;
            ctx.emit("press", state.presses, state.x);
        }
        if ctx.rand(3, ctx.tick()) & 1 == 1 {
            state.x += 1;
        }
    }

    fn hash(state: &PainterState, h: &mut StateHasher) {
        h.write_u32(state.x as u32);
        h.write_u32(state.presses);
    }

    fn draw(state: &PainterState, out: &mut DrawList) {
        out.push(
            0,
            false,
            DrawItem::Circle {
                center: pos(state.x),
                radius: Fx::ONE,
                color: Color::White,
            },
        );
    }

    fn view(state: &PainterState) -> View {
        View {
            center: pos(state.x),
            half_height: Fx::from_int(8),
        }
    }

    fn render(state: &PainterState, plan: &mut RenderPlan) {
        RENDERS.with(|r| r.set(r.get() + 1));
        let view = Painter::view(state);
        plan.camera(
            CameraId(0),
            CameraDesc::new(view).viewport(Viewport::LEFT_HALF),
        );
        plan.camera(
            CameraId(1),
            CameraDesc::new(view).viewport(Viewport::RIGHT_HALF),
        );
        let list = plan.target(TargetId(1), TargetDesc::new([64, 64], view).list());
        Painter::draw(state, list);
        plan.post(PostStage::Final, PostPass::Pixelate { cell: 2 });
        plan.material_params(
            MaterialId::new("flash"),
            [[Fx(state.x); 4]; 4],
            [None, None],
        );
    }

    fn shaders() -> &'static [ShaderSource] {
        BROKEN
    }
}

fn pos(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn input_at(t: u32) -> Inputs {
    let mut i = Inputs::default();
    i.players[0].axis = [(t % 3) as i8 - 1, 0];
    i.players[0].buttons = if t.is_multiple_of(5) {
        buttons::ACTION
    } else {
        0
    };
    i
}

/// Per-tick hashes, events and the replay JSON of 120 ticks, rendering after every tick when `render` is set.
fn run(render: bool) -> (Vec<StateHash>, Vec<String>, String) {
    let mut s = Session::<Painter>::new(PainterConfig { start: 2 }, 11, 30).unwrap();
    let (mut hashes, mut events) = (Vec::new(), Vec::new());
    let mut plan = RenderPlan::default();
    for t in 0..120 {
        hashes.push(s.step(&input_at(t)));
        events.push(format!("{:?}", s.events()));
        if render {
            plan.clear();
            Painter::render(s.state(), &mut plan);
            assert!(!plan.is_default());
            assert_eq!(Painter::shaders().len(), 2);
        }
    }
    (hashes, events, serde_json::to_string(&s.record()).unwrap())
}

#[test]
fn render_never_touches_the_simulation() {
    let before = renders();
    let never = run(false);
    assert_eq!(renders(), before, "a session called render");
    let always = run(true);
    assert_eq!(renders(), before + 120);
    assert_eq!(never, always);
    assert!(never.1.iter().any(|e| e.contains("press")));
}

#[test]
fn seek_record_and_verify_never_render() {
    let mut s = Session::<Painter>::new(PainterConfig { start: 2 }, 11, 30).unwrap();
    let hashes: Vec<StateHash> = (0..90).map(|t| s.step(&input_at(t))).collect();
    let before = renders();
    let replay = s.record();
    assert_eq!(s.seek(45).unwrap(), hashes[44]);
    assert_eq!(s.seek(90).unwrap(), hashes[89]);
    assert_eq!(verify::<Painter>(&replay).unwrap(), None);
    let _ = s.state_json().unwrap();
    assert_eq!(renders(), before, "seek, record or verify called render");
}

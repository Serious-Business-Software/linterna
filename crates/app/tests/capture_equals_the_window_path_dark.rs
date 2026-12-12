//! Conformance test 15 of the render contract, the agent half, with a dark game defined here instead of a showcase
//! game: the agent builds a `GameFrame` and draws it through `Capturer::capture_frame`, so its captures include the
//! game's ambient light.

use agent::{Engine, NoProgress, parse_command};
use app::Catalog;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::session::Session;
use game::{Color, ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;
use runtime::config::SNAPSHOT_EVERY;

fn decode(path: &std::path::Path) -> RgbaImage {
    let decoder = png::Decoder::new(std::fs::File::open(path).unwrap());
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    RgbaImage {
        width: info.width,
        height: info.height,
        pixels,
    }
}

/// The frame every capture path should draw for `session`'s current state.
fn expected<G: Game>(session: &Session<G>, size: [u32; 2]) -> RgbaImage {
    let state = session.state();
    let mut list = DrawList::default();
    G::draw(state, &mut list);
    let mut plan = RenderPlan::default();
    G::render(state, &mut plan);
    let (view, background, ambient) = (G::view(state), G::background(state), G::ambient(state));
    let tick = session.tick_index();
    let frame = GameFrame::still(&list, &plan, view, background, ambient, tick, G::TICK_RATE);
    Capturer::new()
        .unwrap()
        .capture_frame(&frame, size)
        .unwrap()
        .0
}

/// A white floor that moves one unit a tick, under a dim ambient light.
#[derive(Clone)]
struct Dark;

impl Game for Dark {
    type Config = u8;
    type State = u8;
    const NAME: &'static str = "dark";
    const TICK_RATE: u32 = 60;

    fn init(_: &u8, _: u32) -> Result<u8, ConfigError> {
        Ok(0)
    }

    fn tick(s: &mut u8, _: &Inputs, _: &mut TickCtx) {
        *s = s.wrapping_add(1);
    }

    fn hash(s: &u8, h: &mut StateHasher) {
        h.write_u32(u32::from(*s));
    }

    fn draw(s: &u8, out: &mut DrawList) {
        let center = WorldPos::from_units(Fx::from_int(i32::from(*s) - 20), Fx::ZERO);
        let half = Vec2Fx::new(Fx::from_int(30), Fx::from_int(20));
        out.push(
            1,
            false,
            DrawItem::Rect {
                center,
                half,
                color: Color::White,
            },
        );
    }

    fn view(_: &u8) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(45),
        }
    }

    fn ambient(_: &u8) -> u8 {
        80
    }
}

#[test]
fn the_agent_capture_includes_the_games_ambient_light() {
    let root = std::env::temp_dir().join(format!("linterna-agent-dark-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut session = Session::<Dark>::new(0, 1, SNAPSHOT_EVERY).unwrap();
    for _ in 0..20 {
        session.step(&Inputs::default());
    }
    assert!(Dark::ambient(session.state()) < 255, "the game is dark");
    let registry = Catalog::new()
        .game::<Dark>("0", "a dark test game")
        .agent_registry(false);
    let mut engine = Engine::with_root(registry, &root).unwrap();
    let mut run = |line: &str| {
        let cmd = parse_command(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        let response = engine.execute(cmd, &NoProgress).unwrap();
        serde_json::to_value(response).unwrap()
    };
    let opened = run(r#"{"command": "open", "game": "dark", "seed": 1}"#);
    let id = opened["session"].as_str().unwrap().to_string();
    run(&format!(
        r#"{{"command": "step", "session": "{id}", "ticks": 20}}"#
    ));
    let captured = run(&format!(
        r#"{{"command": "capture", "session": "{id}", "size": [320, 180]}}"#
    ));
    let image = decode(std::path::Path::new(captured["path"].as_str().unwrap()));
    let want = expected(&session, [320, 180]);
    assert!(
        image.pixels == want.pixels,
        "the agent's capture leaves out ambient light"
    );
    let state = session.state();
    let (mut list, plan) = (DrawList::default(), RenderPlan::default());
    Dark::draw(state, &mut list);
    let lit = GameFrame::still(
        &list,
        &plan,
        Dark::view(state),
        None,
        255,
        session.tick_index(),
        60,
    );
    let lit = Capturer::new()
        .unwrap()
        .capture_frame(&lit, [320, 180])
        .unwrap()
        .0;
    assert!(
        image.pixels != lit.pixels,
        "the ambient light changes the capture"
    );
    let _ = std::fs::remove_dir_all(&root);
}

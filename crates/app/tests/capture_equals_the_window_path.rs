//! Conformance test 15 of the render contract, capture half: `game-capture`, F9 bug reports and the agent all build
//! a `GameFrame` and draw it through `Capturer::capture_frame`, so they draw the game's plan, and the agent's
//! captures now include the game's ambient light.

use agent::{Engine, NoProgress, parse_command};
use app::game_cmd::capture_image;
use app::registry::agent_registry_with_previews;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, Viewport};
use game::session::Session;
use game::{Color, ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;
use runtime::bug_report::{SCREENSHOT_SIZE, save};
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

#[test]
fn the_agent_capture_includes_the_games_ambient_light() {
    let root = std::env::temp_dir().join(format!("linterna-agent-ambient-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let registry = agent_registry_with_previews();
    let entry = registry.get("warren").unwrap();
    let config = serde_json::from_str(entry.default_config).unwrap();
    let mut session = Session::<warren::Warren>::from_json(config, 1, SNAPSHOT_EVERY).unwrap();
    for _ in 0..20 {
        session.step(&Inputs::default());
    }
    assert!(
        warren::Warren::ambient(session.state()) < 255,
        "warren is dark"
    );
    let mut engine = Engine::with_root(agent_registry_with_previews(), &root).unwrap();
    let mut run = |line: &str| {
        let cmd = parse_command(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        let response = engine.execute(cmd, &NoProgress).unwrap();
        serde_json::to_value(response).unwrap()
    };
    let opened = run(r#"{"command": "open", "game": "warren", "seed": 1}"#);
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
    let _ = std::fs::remove_dir_all(&root);
}

/// A white floor seen by one camera in the right half of the screen, on black.
#[derive(Clone)]
struct Split;

impl Game for Split {
    type Config = u8;
    type State = u8;
    const NAME: &'static str = "split";
    const TICK_RATE: u32 = 60;

    fn init(_: &u8, _: u32) -> Result<u8, ConfigError> {
        Ok(0)
    }

    fn tick(_: &mut u8, _: &Inputs, _: &mut TickCtx) {}

    fn hash(s: &u8, h: &mut StateHasher) {
        h.write_u32(u32::from(*s));
    }

    fn draw(_: &u8, out: &mut DrawList) {
        let half = Vec2Fx::new(Fx::from_int(40), Fx::from_int(20));
        let floor = DrawItem::Rect {
            center: WorldPos::default(),
            half,
            color: Color::White,
        };
        out.push(1, false, floor);
    }

    fn view(_: &u8) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn background(_: &u8) -> Option<Color> {
        Some(Color::Black)
    }

    fn render(_: &u8, plan: &mut RenderPlan) {
        let camera = CameraDesc::new(Self::view(&0)).viewport(Viewport::RIGHT_HALF);
        plan.camera(CameraId(0), camera);
    }
}

#[test]
fn game_capture_and_bug_reports_draw_the_plan() {
    let session = Session::<Split>::new(0, 1, SNAPSHOT_EVERY).unwrap();
    let image = capture_image(&session, [320, 180]).unwrap();
    assert_eq!(
        image.pixel(40, 90),
        [10, 10, 12, 255],
        "outside the camera: the black background"
    );
    assert_eq!(image.pixel(280, 90), [255; 4], "inside the camera");
    assert!(image.pixels == expected(&session, [320, 180]).pixels);
    let dir = std::env::temp_dir().join(format!("linterna-split-report-{}", std::process::id()));
    let folder = save(&session, &dir).unwrap();
    let shot = decode(&folder.join("screenshot.png"));
    assert!(shot.pixels == expected(&session, SCREENSHOT_SIZE).pixels);
    let _ = std::fs::remove_dir_all(&dir);
}

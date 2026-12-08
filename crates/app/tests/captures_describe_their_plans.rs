//! The render contract's capture descriptions: the agent's capture description and `game-capture`'s JSON carry
//! `describe_plan` (the plan and the warnings drawing it reported) when the game's plan is not default, and nothing
//! new when it is, so existing descriptions and output are unchanged.

use agent::{Command, Engine, NoProgress, Registry, Response, StepInputs, entry};
use app::game_cmd::{Common, GameCommand, execute};
use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, TargetId};
use game::session::Session;
use game::{ConfigError, DrawItem, DrawList, Game, Inputs, Rgba, StateHasher, TickCtx, View};
use render::capture::{Capturer, describe_plan};
use render::compose::GameFrame;
use runtime::config::SNAPSHOT_EVERY;

/// One camera, and a world item drawing target 7, which the plan never declares.
struct Planned;

impl Game for Planned {
    type Config = u8;
    type State = u32;
    const NAME: &'static str = "planned";
    const TICK_RATE: u32 = 60;

    fn init(_: &u8, _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }

    fn tick(s: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *s += 1;
    }

    fn hash(s: &u32, h: &mut StateHasher) {
        h.write_u32(*s);
    }

    fn draw(_: &u32, list: &mut DrawList) {
        let item = DrawItem::Target {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half: Vec2Fx::new(Fx::ONE, Fx::ONE),
            target: TargetId(7),
            source: None,
            angle: Angle::ZERO,
            flip_x: false,
            flip_y: false,
            tint: Rgba::rgb(255, 255, 255),
            layer: 0,
        };
        list.push(1, false, item);
    }

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }

    fn render(_: &u32, plan: &mut RenderPlan) {
        plan.camera(CameraId(2), CameraDesc::new(Planned::view(&0)));
    }
}

/// What `describe_plan` says for `Planned` after `ticks` ticks.
fn expected(ticks: u32) -> String {
    let mut session =
        Session::<Planned>::from_json(serde_json::json!(0), 1, SNAPSHOT_EVERY).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    let state = session.state();
    let mut list = DrawList::default();
    Planned::draw(state, &mut list);
    let mut plan = RenderPlan::default();
    Planned::render(state, &mut plan);
    let frame = GameFrame::still(&list, &plan, Planned::view(state), None, 255, ticks, 60);
    let (_, report) = Capturer::new()
        .unwrap()
        .capture_frame(&frame, [320, 180])
        .unwrap();
    assert!(!report.warnings.is_empty(), "the missing target warns");
    describe_plan(&plan, &report)
}

fn capture_description(e: &mut Engine, game: &str, dir: &std::path::Path) -> String {
    let open = Command::Open {
        game: game.into(),
        seed: 1,
        config: None,
        sets: Vec::new(),
    };
    let Ok(Response::Opened { session, .. }) = e.execute(open, &NoProgress) else {
        panic!("expected Opened");
    };
    let step = Command::Step {
        session: session.clone(),
        ticks: 3,
        inputs: StepInputs::default(),
    };
    e.execute(step, &NoProgress).unwrap();
    let cmd = Command::Capture {
        session,
        dir: Some(dir.to_path_buf()),
        size: [320, 180],
    };
    let Ok(Response::Captured { description, .. }) = e.execute(cmd, &NoProgress) else {
        panic!("expected Captured");
    };
    description
}

#[test]
fn captures_describe_their_plans_only_when_there_is_one() {
    let dir = std::env::temp_dir().join(format!("linterna-plan-describe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let want = expected(3);
    assert!(want.contains("cameras 2"), "{want}");

    let mut e = Engine::new(Registry {
        entries: vec![
            entry::<Planned>("0", "Planned"),
            entry::<pong::Pong>(include_str!("../../pong/pong.json"), "Pong"),
        ],
    });
    let planned = capture_description(&mut e, "planned", &dir);
    assert!(planned.ends_with(&format!("\n{want}")), "{planned}");
    let pong = capture_description(&mut e, "pong", &dir);
    assert!(!pong.contains("plan:"), "{pong}");

    let out = dir.join("planned.png");
    let cmd = GameCommand::Capture {
        common: Common::default(),
        tick: 3,
        out: out.clone(),
        size: [320, 180],
    };
    let json = execute::<Planned>("0", cmd).unwrap().unwrap();
    assert_eq!(json["plan"], want.as_str());
    let pong_cmd = GameCommand::Capture {
        common: Common::default(),
        tick: 3,
        out: dir.join("pong.png"),
        size: [320, 180],
    };
    let json = execute::<pong::Pong>(include_str!("../../pong/pong.json"), pong_cmd)
        .unwrap()
        .unwrap();
    assert!(json.get("plan").is_none(), "{json}");
    let _ = std::fs::remove_dir_all(&dir);
}

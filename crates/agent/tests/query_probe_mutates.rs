//! Replay-queries contract test 10: a probe closure that changes the game's hashed state makes the query's re-run
//! leave its recording, which answers `replay` and nothing else (rules 5 and 9).

use agent::{Command, Engine, ErrorCode, NoProgress, Registry, entry};
use game::session::Session;
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use serde::Serialize;
use serde_json::json;

#[derive(Clone, Debug, Default, Serialize)]
struct Meddled {
    x: i32,
}

/// Probes `meddle` with a closure that bumps the hashed state: a game bug rule 5 catches.
struct Meddler;

impl Game for Meddler {
    type Config = u32;
    type State = Meddled;
    const NAME: &'static str = "meddler";
    const TICK_RATE: u32 = 60;

    fn init(_: &u32, _: u32) -> Result<Meddled, ConfigError> {
        Ok(Meddled::default())
    }

    fn tick(state: &mut Meddled, _: &Inputs, ctx: &mut TickCtx) {
        state.x += 1;
        ctx.probe("meddle", 0, || {
            state.x += 100;
            json!(state.x)
        });
    }

    fn hash(state: &Meddled, h: &mut StateHasher) {
        h.write_i32(state.x);
    }

    fn draw(_: &Meddled, _: &mut DrawList) {}

    fn view(_: &Meddled) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
}

#[test]
fn a_probe_that_changes_state_fails_the_query() {
    let mut s = Session::<Meddler>::from_json(json!(0), 1, 600).unwrap();
    for _ in 0..10 {
        s.step(&Inputs::default());
    }
    let dir = std::env::temp_dir().join(format!("linterna-rq-meddle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&s.record()).unwrap()).unwrap();
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Meddler>("0", "Meddler")],
    });
    let query = |questions: serde_json::Value| Command::Query {
        path: path.clone(),
        questions: questions.as_array().unwrap().clone(),
        from: None,
        to: None,
    };
    let quiet = engine.execute(query(json!([{"changed": "/x"}])), &NoProgress);
    assert!(
        quiet.is_ok(),
        "without a probes question the closure never runs: {quiet:?}"
    );
    let e = engine
        .execute(query(json!([{"probes": {"kind": "meddle"}}])), &NoProgress)
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::Replay);
    let want = "the replay diverged at tick 1 (hash) while queried, which verify reports as tick 0; nothing was \
                answered";
    assert_eq!(e.message, want);
}

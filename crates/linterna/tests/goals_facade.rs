//! DG-15: a game in its own repository writes its goal bot through the facade alone (contract rule 28, test 26).

use linterna::goals::evaluate::evaluate;
use linterna::goals::exec::LocalPool;
use linterna::goals::runner::{GoalRunner, runner};
use linterna::goals::status::Status;
use linterna::goals::{Candidate, GoalsFile};
use linterna::prelude::*;

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct StepConfig {
    goal: i32,
}

#[derive(Clone, serde::Serialize)]
struct Steps {
    x: i32,
    goal: i32,
}

struct StepGame;

impl Game for StepGame {
    type Config = StepConfig;
    type State = Steps;
    const NAME: &'static str = "steps";
    const TICK_RATE: u32 = 60;

    fn init(config: &StepConfig, _seed: u32) -> Result<Steps, ConfigError> {
        Ok(Steps {
            x: 0,
            goal: config.goal,
        })
    }

    fn tick(state: &mut Steps, inputs: &Inputs, ctx: &mut TickCtx) {
        state.x += i32::from(inputs.players[0].axis[0]);
        if state.x == state.goal {
            ctx.emit("arrived", 0, state.x);
        }
    }

    fn hash(state: &Steps, h: &mut StateHasher) {
        h.write_u32(state.x as u32);
    }

    fn draw(_state: &Steps, _out: &mut DrawList) {}

    fn view(_state: &Steps) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }
}

/// Walks right until it arrives.
struct Walker;

impl Bot<StepGame> for Walker {
    fn start(_config: &StepConfig, _state: &Steps, _slot: u8) -> Walker {
        Walker
    }

    fn intent(&mut self, state: &Steps, _tick: u32, _rng: &mut Rng) -> Intent {
        let mut intent = Intent::default();
        intent.player.axis[0] = if state.x < state.goal { 1 } else { 0 };
        intent
    }
}

const RUNNER: GoalRunner = runner::<StepGame, Walker>("walker", "walks right");

#[test]
fn a_bot_written_through_the_facade_runs_goals() {
    let file: GoalsFile = serde_json::from_value(serde_json::json!({
        "version": 1, "game": "steps", "seed": 1,
        "config": { "goal": 30 },
        "players": [{ "slot": 0, "bot": "walker" }],
        "profiles": { "expert": "expert" },
        "run": { "stops": [{ "event": { "kind": "arrived" } }], "max_seconds": 10 },
        "metrics": { "arrive": { "time_to": { "event": { "kind": "arrived" } } } },
        "goals": [{ "name": "arrives", "profile": "expert", "metric": "arrive", "stat": { "rate": "reached" },
                    "target": { "at_least": 900 }, "unit": "per_mille" }]
    }))
    .unwrap();
    let file = RUNNER
        .load(&file, &serde_json::json!({ "goal": 30 }))
        .unwrap();
    let e = evaluate(
        &file,
        &RUNNER,
        &mut LocalPool { jobs: 2 },
        &Candidate::base(0),
        0..64,
    )
    .unwrap();
    assert_eq!(e.goals[0].status, Status::Met, "{:?}", e.goals[0]);
    assert!(e.records.iter().all(|r| r.stopped_by == 0 && r.ticks >= 30));
}

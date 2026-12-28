//! DG-3a: runs follow the run loop, seeds and stops of contract rules 8 and 9 (tests 7 and 8).

use fixed::{Rng, rand};
use game::session::Session;
use game::{Inputs, PlayerInput};
use goals::conformance::{Corridor, CorridorBot, CorridorConfig, CorridorState};
use goals::{
    Bot, GoalsFile, Intent, ResolvedFile, STREAM_BOT, STREAM_GAME, bot_seed, game_seed, play,
    resolve,
};
use serde_json::{Value, json};

fn file(extra: Value) -> ResolvedFile {
    let mut v = json!({
        "version": 1,
        "game": "corridor",
        "seed": 41,
        "players": [{ "slot": 0, "bot": "corridor-runner" }],
        "profiles": { "a_perfect": "perfect", "b_novice": "novice" },
        "run": { "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }], "max_seconds": 30 },
        "metrics": { "t": { "time_to": { "event": { "kind": "cleared" } } } },
        "goals": [
            { "name": "g", "profile": "a_perfect", "metric": "t", "stat": { "percentile": 50 },
              "target": { "at_most": 20 }, "unit": "seconds" },
            { "name": "h", "profile": "b_novice", "metric": "t", "stat": { "percentile": 50 },
              "target": { "at_most": 20 }, "unit": "seconds" }
        ]
    });
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    let f: GoalsFile = serde_json::from_value(v).unwrap();
    let config = serde_json::to_value(CorridorConfig::default()).unwrap();
    resolve(f, 60, config, &|_| Ok(())).unwrap()
}

fn config() -> Value {
    serde_json::to_value(CorridorConfig::default()).unwrap()
}

#[test]
fn corridor_run_matches_a_session() {
    let f = file(json!({}));
    for (profile, run) in [(0u16, 0u32), (1, 0), (1, 7), (1, 1_000_003)] {
        let mut played = Vec::new();
        let outcome =
            play::<Corridor, CorridorBot>(&f, &config(), profile, run, false, &mut |_, i| {
                played.push(*i);
                Ok(())
            })
            .unwrap();
        assert_eq!(outcome.game_seed, rand(41, run, 0, STREAM_GAME));
        assert_eq!(outcome.game_seed, game_seed(41, run));
        assert_eq!(outcome.bot_seeds, vec![rand(41, run, 0, STREAM_BOT)]);
        assert_eq!(outcome.bot_seeds, vec![bot_seed(41, run, 0)]);
        assert_eq!(outcome.ticks as usize, played.len());
        let mut session =
            Session::<Corridor>::new(CorridorConfig::default(), outcome.game_seed, 60).unwrap();
        for i in &played {
            session.step(i);
        }
        assert_eq!(session.hash(), outcome.final_hash);
        let recorded =
            play::<Corridor, CorridorBot>(&f, &config(), profile, run, true, &mut |_, _| Ok(()))
                .unwrap();
        assert_eq!(recorded.final_hash, outcome.final_hash);
        assert_eq!(recorded.replay.unwrap().inputs, played);
    }
    // The perfect bot clears; the seeds do not depend on the profile.
    let perfect =
        play::<Corridor, CorridorBot>(&f, &config(), 0, 3, false, &mut |_, _| Ok(())).unwrap();
    let novice =
        play::<Corridor, CorridorBot>(&f, &config(), 1, 3, false, &mut |_, _| Ok(())).unwrap();
    assert_eq!(perfect.stopped_by, 1);
    assert_eq!(perfect.ticks, 500);
    assert_eq!(
        (perfect.game_seed, &perfect.bot_seeds),
        (novice.game_seed, &novice.bot_seeds)
    );
}

/// Holds Action on its own slot's bit, so the played inputs show which slot each bot was started for.
struct SlotBot(u8);

impl Bot<Corridor> for SlotBot {
    fn start(_: &CorridorConfig, _: &CorridorState, slot: u8) -> SlotBot {
        SlotBot(slot)
    }

    fn intent(&mut self, _: &CorridorState, _: u32, _: &mut Rng) -> Intent {
        Intent {
            player: PlayerInput {
                axis: [1, 0],
                buttons: 1 << self.0,
            },
            aim: None,
            ..Intent::default()
        }
    }
}

#[test]
fn each_bot_starts_with_its_slot() {
    let f = file(json!({
        "players": [
            { "slot": 2, "bot": "slot" },
            { "slot": 0, "bot": "slot", "profile": "a_perfect" }
        ]
    }));
    let mut seen: Vec<Inputs> = Vec::new();
    let outcome = play::<Corridor, SlotBot>(&f, &config(), 0, 9, false, &mut |_, i| {
        seen.push(*i);
        Ok(())
    })
    .unwrap();
    let last = seen.last().unwrap();
    assert_eq!(last.players[0].buttons, 1);
    assert_eq!(last.players[2].buttons, 4);
    assert_eq!(last.players[1], PlayerInput::default());
    assert_eq!(
        outcome.bot_seeds,
        vec![bot_seed(41, 9, 2), bot_seed(41, 9, 0)]
    );
}

fn stopped(stops: Value, check_every: u32, max_seconds: u32) -> (u16, u32) {
    let f = file(json!({
        "run": { "stops": stops, "max_seconds": max_seconds, "check_every": check_every }
    }));
    let o = play::<Corridor, CorridorBot>(&f, &config(), 0, 3, false, &mut |_, _| Ok(())).unwrap();
    (o.stopped_by, o.ticks)
}

#[test]
fn stops_in_order_and_condition_lag() {
    // The perfect bot clears 1000 units at 2 per tick at tick 500; `cleared` and `run_end` match on the same tick.
    assert_eq!(
        stopped(
            json!([{ "event": { "kind": "cleared" } }, "run_end"]),
            6,
            30
        ),
        (0, 500)
    );
    assert_eq!(
        stopped(
            json!(["run_end", { "event": { "kind": "cleared" } }]),
            6,
            30
        ),
        (0, 500)
    );
    assert_eq!(
        stopped(
            json!([{ "event": { "kind": "nothing" } }, "run_end"]),
            6,
            30
        ),
        (1, 500)
    );
    // x reaches 102 at tick 51: exact with check_every 1, at the next multiple of 10 with 10.
    assert_eq!(
        stopped(json!([{ "condition": "/x >= 102" }]), 1, 30),
        (0, 51)
    );
    assert_eq!(
        stopped(json!([{ "condition": "/x >= 102" }]), 10, 30),
        (0, 60)
    );
    // Within a tick the earlier stop wins.
    assert_eq!(
        stopped(
            json!([{ "condition": "/x >= 100" }, { "condition": "/x >= 2" }]),
            10,
            30
        ),
        (1, 10)
    );
    // The tick limit is the last index.
    assert_eq!(
        stopped(json!([{ "event": { "kind": "cleared" } }]), 6, 1),
        (1, 60)
    );
    assert_eq!(stopped(json!([]), 6, 2), (0, 120));
    // A condition on a value of the wrong type ends the evaluation.
    let f =
        file(json!({ "run": { "stops": [{ "condition": "/hazards >= 1" }], "max_seconds": 5 } }));
    let err =
        play::<Corridor, CorridorBot>(&f, &config(), 0, 3, false, &mut |_, _| Ok(())).unwrap_err();
    assert!(
        matches!(
            err,
            goals::GoalsError::Condition {
                run: 3,
                tick: 6,
                ..
            }
        ),
        "{err:?}"
    );
}

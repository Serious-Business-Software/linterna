//! The platformer takes new tuning while it runs (`Game::retune`), and refuses a bad value as it does at the start.

use linterna::prelude::*;
use linterna::runtime::launch::{LiveEdit, LiveSession, MemoryProfile, ScriptedClock};
use samples::platformer::{HALF, Platformer, PlatformerConfig, PlatformerState};
use serde_json::{Value, json};

type Live = LiveSession<Platformer, MemoryProfile, ScriptedClock>;

fn hold(axis: i8, buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [axis, 0],
        buttons,
    };
    inputs
}

fn live() -> Live {
    let session = Session::new(PlatformerConfig::default(), 1, 60).unwrap();
    LiveSession::from_session(session, None, 60).unwrap()
}

fn steps(live: &mut Live, ticks: u32, inputs: Inputs) {
    (0..ticks).for_each(|_| _ = live.step(&inputs));
}

/// The default config with the value at `key` replaced.
fn with(key: &str, value: Value) -> Value {
    let mut config = serde_json::to_value(PlatformerConfig::default()).unwrap();
    config[key] = value;
    config
}

/// All of a state but its config.
fn played(state: &PlatformerState) -> Value {
    let mut state = serde_json::to_value(state).unwrap();
    state.as_object_mut().unwrap().remove("config").unwrap();
    state
}

/// How high the player's feet get over the ground in one jump.
fn jump(live: &mut Live) -> Fx {
    steps(live, 60, hold(0, 0));
    assert!(live.session().state().on_ground);
    let mut peak = Fx::ZERO;
    for tick in 0..240 {
        live.step(&hold(0, if tick == 0 { buttons::ACTION } else { 0 }));
        peak = peak.max(live.session().state().pos.y - HALF.y);
    }
    peak
}

#[test]
fn new_tuning_keeps_all_the_player_did_and_the_next_jump_has_it() {
    let mut live = live();
    // One coin and one fall, then up in the air on the way to the right.
    let config = PlatformerConfig {
        start: [9, 1],
        ..PlatformerConfig::default()
    };
    let session = Session::new(config, 1, 60).unwrap();
    let mut far = Live::from_session(session, None, 60).unwrap();
    steps(&mut far, 200, hold(1, 0));
    steps(&mut far, 12, hold(1, buttons::ACTION));
    let before = far.session().state().clone();
    assert!(before.coins != 0 && before.falls > 0 && before.vel.y != Fx::ZERO);
    let tick = far.session().tick_index();
    let mut config = with("jump_speed", json!(39322));
    config["start"] = json!([9, 1]);
    assert_eq!(far.edit_config(config).unwrap(), LiveEdit::Retuned);
    assert_eq!(far.session().tick_index(), tick);
    assert_eq!(played(far.session().state()), played(&before));
    assert_eq!(far.session().state().config.jump_speed, Fx(39322));

    let low = jump(&mut live);
    live.edit_config(with("jump_speed", json!(39322))).unwrap();
    let high = jump(&mut live);
    assert!(low < Fx::from_int(5) && high > Fx::from_int(8));
}

#[test]
fn a_new_start_is_where_the_next_fall_ends() {
    let mut live = live();
    steps(&mut live, 60, hold(0, 0));
    let pos = live.session().state().pos;
    live.edit_config(with("start", json!([9, 1]))).unwrap();
    assert_eq!(live.session().state().pos, pos, "the player stays");
    let mut ticks = 0;
    while live.session().state().falls == 0 {
        live.step(&hold(1, 0));
        ticks += 1;
        assert!(ticks < 600);
    }
    let expected = Vec2Fx::new(Fx::from_int(9), Fx::from_int(1));
    assert_eq!(live.session().state().pos, expected);
}

#[test]
fn a_bad_value_is_refused_by_its_name_and_the_game_goes_on() {
    let mut live = live();
    steps(&mut live, 100, hold(1, 0));
    let (hash, config) = (live.session().hash(), live.config().clone());
    let positive = ["gravity", "jump_speed", "run_speed", "max_fall"];
    let bad = positive.map(|key| [(key, json!(0)), (key, json!(-1))]);
    let start = ("start", json!([-6, 0]));
    for (key, value) in bad.into_iter().flatten().chain([start]) {
        let config: PlatformerConfig = serde_json::from_value(with(key, value.clone())).unwrap();
        let first = Platformer::init(&config, 1).unwrap_err().to_string();
        assert!(first.starts_with(&format!("{key}: ")), "{first}");
        for tried in [false, true] {
            let config = with(key, value.clone());
            let error = match tried {
                true => live.try_config(config).unwrap_err(),
                false => live.edit_config(config).unwrap_err(),
            };
            assert!(error.to_string().contains(&first), "{error}");
        }
    }
    assert_eq!((live.session().hash(), live.config()), (hash, &config));
    let ticks = live.session().state().ticks;
    steps(&mut live, 10, hold(1, 0));
    assert_eq!(live.session().state().ticks, ticks + 10);
}

#[test]
fn the_same_values_and_bad_ones_change_nothing() {
    let mut state = Platformer::init(&PlatformerConfig::default(), 1).unwrap();
    let before = serde_json::to_value(&state).unwrap();
    assert!(Platformer::retune(&mut state, &PlatformerConfig::default()));
    assert_eq!(serde_json::to_value(&state).unwrap(), before);
    // The engine has checked a config before it gets here. Another caller may not have.
    let gravity = Fx::ZERO;
    let bad = PlatformerConfig {
        gravity,
        ..PlatformerConfig::default()
    };
    assert!(!Platformer::retune(&mut state, &bad));
    assert_eq!(serde_json::to_value(&state).unwrap(), before);
}

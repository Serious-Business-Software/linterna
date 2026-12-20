//! RB contract tests 2, 3 (watch part), 4 and the state-mode refusals of 9: `watch`, `ignore` and `ignore_initial`.

use agent::branch::{BranchReport, BranchSpec, Divergence, run};
use agent::{ErrorCode, GameEntry, NoProgress, StepInputs, entry};
use fixed::{Fx, WorldPos};
use game::replay::GameReplay;
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, PlayerInput, StateHasher, TickCtx, View};
use pong::Pong;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Serialize, Deserialize, JsonSchema)]
struct LateConfig {
    k: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LateState {
    k: i32,
    x: i32,
    t: u32,
}

/// Copies `k` into its state at init and first adds it to `x` in the step from tick 40 to 41. Button 1 emits a
/// `beep` and changes nothing.
struct Late;

impl Game for Late {
    type Config = LateConfig;
    type State = LateState;
    const NAME: &'static str = "late";
    const TICK_RATE: u32 = 60;
    fn init(config: &LateConfig, _seed: u32) -> Result<LateState, ConfigError> {
        Ok(LateState {
            k: config.k,
            x: 0,
            t: 0,
        })
    }
    fn tick(state: &mut LateState, inputs: &Inputs, ctx: &mut TickCtx) {
        if state.t >= 40 {
            state.x += state.k;
        }
        state.t += 1;
        if inputs.players[0].buttons & 1 != 0 {
            ctx.emit("beep", 0, 1);
        }
    }
    fn hash(state: &LateState, h: &mut StateHasher) {
        h.write_i32(state.k);
        h.write_i32(state.x);
        h.write_u32(state.t);
    }
    fn draw(_state: &LateState, _out: &mut DrawList) {}
    fn view(_state: &LateState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

fn late() -> GameEntry {
    entry::<Late>(r#"{"k": 1}"#, "Late")
}

fn late_replay() -> GameReplay {
    let mut s = Session::<Late>::from_json(json!({"k": 1}), 1, 60).unwrap();
    for _ in 0..100 {
        s.step(&Inputs::default());
    }
    s.record()
}

fn pong() -> GameEntry {
    entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")
}

fn pong_replay(ticks: u32) -> GameReplay {
    let mut s = Session::<Pong>::from_json(json!({}), 1, 60).unwrap();
    for _ in 0..ticks {
        s.step(&Inputs::default());
    }
    s.record()
}

fn div(tick: u32, what: &str) -> Option<Divergence> {
    Some(Divergence {
        tick,
        what: what.into(),
    })
}

fn pointers(r: &BranchReport, tick: u32) -> Vec<String> {
    let d = r
        .diffs
        .iter()
        .find(|d| d.tick == tick)
        .expect("a diff at that tick");
    d.diff.changes.iter().map(|c| c.pointer.clone()).collect()
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_config_change_is_judged_by_its_effect_in_state_mode() {
    let (entry, replay) = (late(), late_replay());
    let k2 = || BranchSpec {
        sets: strings(&["/k=2"]),
        ..BranchSpec::default()
    };
    let go = |spec: BranchSpec| run(&entry, &replay, &spec, &NoProgress).unwrap().0;
    let hash = go(k2());
    assert_eq!(hash.first_divergence, div(0, "hash"));
    assert_eq!(pointers(&hash, 0), ["/k"]);
    let ignored = go(BranchSpec {
        ignore: strings(&["/k"]),
        ..k2()
    });
    assert_eq!(ignored.first_divergence, div(41, "state"));
    assert_eq!(pointers(&ignored, 41), ["/x"]);
    let watched = go(BranchSpec {
        watch: strings(&["/x"]),
        ..k2()
    });
    assert_eq!(watched.first_divergence, div(41, "state"));
    let initial = go(BranchSpec {
        ignore_initial: true,
        diff_at: vec![0, 41],
        ..k2()
    });
    assert_eq!(initial.first_divergence, div(41, "state"));
    assert_eq!(pointers(&initial, 0), ["/k"]);
    assert_eq!(pointers(&initial, 41), ["/x"]);
    let ticks: Vec<_> = initial.diffs.iter().map(|d| d.tick).collect();
    assert_eq!(ticks, [0, 41]);
}

#[test]
fn ignore_initial_finds_where_a_pong_speed_change_first_moves_the_ball() {
    let replay = pong_replay(200);
    let mut base = Session::<Pong>::from_json(json!({}), 1, 60).unwrap();
    let mut moved = 0;
    while base.state_json().unwrap()["ball"] == json!([0, 0]) {
        base.step(&Inputs::default());
        moved += 1;
    }
    assert_eq!(moved, 46);
    let spec = BranchSpec {
        sets: strings(&["/ball_speed=\"14\""]),
        ignore_initial: true,
        ..BranchSpec::default()
    };
    let r = run(&pong(), &replay, &spec, &NoProgress).unwrap().0;
    assert_eq!(r.first_divergence, div(moved, "state"));
    let at_zero = pointers(&r, 0);
    assert!(
        at_zero.contains(&"/params/ball_speed".to_string()),
        "{at_zero:?}"
    );
    assert!(at_zero.contains(&"/speed".to_string()), "{at_zero:?}");
    let watch_speed = BranchSpec {
        watch: strings(&["/speed"]),
        ..spec
    };
    let refused = run(&pong(), &replay, &watch_speed, &NoProgress)
        .err()
        .map(|e| e.code);
    assert_eq!(refused, Some(ErrorCode::BadInputs));
}

#[test]
fn watching_the_scores_finds_the_first_tick_they_differ() {
    let replay = pong_replay(3000);
    let mut up = Inputs::default();
    up.players[0] = PlayerInput {
        axis: [0, 1],
        buttons: 0,
    };
    let (at, ticks) = (300, 120);
    let mut base = Session::<Pong>::from_json(json!({}), 1, 60).unwrap();
    let mut branch = base.clone();
    let mut expected = None;
    for t in 0..3000u32 {
        base.step(&replay.inputs[t as usize]);
        branch.step(if (at..at + ticks).contains(&t) {
            &up
        } else {
            &replay.inputs[t as usize]
        });
        if expected.is_none()
            && base.state_json().unwrap()["scores"] != branch.state_json().unwrap()["scores"]
        {
            expected = Some(t + 1);
        }
    }
    let expected = expected.expect("the branch must score at a different tick within the replay");
    let spec = BranchSpec {
        at,
        inputs: Some(StepInputs::Hold(up)),
        ticks: Some(ticks),
        watch: strings(&["/scores"]),
        ..BranchSpec::default()
    };
    let r = run(&pong(), &replay, &spec, &NoProgress).unwrap().0;
    assert_eq!(r.first_divergence, div(expected, "state"));
    assert!(
        pointers(&r, expected)
            .iter()
            .all(|p| p.starts_with("/scores/"))
    );
}

#[test]
fn events_alone_diverge_in_hash_mode_and_not_in_state_mode() {
    let replay = late_replay();
    let mut beep = Inputs::default();
    beep.players[0].buttons = 1;
    let spec = BranchSpec {
        at: 10,
        inputs: Some(StepInputs::Hold(beep)),
        ticks: Some(1),
        ..BranchSpec::default()
    };
    let hash = run(&late(), &replay, &spec, &NoProgress).unwrap().0;
    assert_eq!(hash.first_divergence, div(11, "events"));
    let state = BranchSpec {
        ignore: strings(&["/nothing"]),
        ..spec
    };
    let r = run(&late(), &replay, &state, &NoProgress).unwrap().0;
    assert_eq!(r.first_divergence, None);
}

#[test]
fn state_mode_pointers_are_checked() {
    let replay = late_replay();
    let refused = |spec: BranchSpec| run(&late(), &replay, &spec, &NoProgress).err().unwrap();
    let e = refused(BranchSpec {
        watch: strings(&["x"]),
        ..BranchSpec::default()
    });
    assert_eq!(e.code, ErrorCode::BadPointer);
    let e = refused(BranchSpec {
        ignore: strings(&["k"]),
        ..BranchSpec::default()
    });
    assert_eq!(e.code, ErrorCode::BadPointer);
    let e = refused(BranchSpec {
        watch: strings(&["/xx"]),
        ..BranchSpec::default()
    });
    assert_eq!(
        (e.code, e.valid),
        (ErrorCode::BadPointer, strings(&["/k", "/t", "/x"]))
    );
    let many = (0..17).map(|i| format!("/x/{i}")).collect();
    assert_eq!(
        refused(BranchSpec {
            watch: many,
            ..BranchSpec::default()
        })
        .code,
        ErrorCode::Limit
    );
}

//! Debugging a run (run-inspect step): per-tick traces, `diff_runs`, the lockstep `compare_runs`, the `Bot` shape and
//! config patches for A/B runs. The toy game has a crate list the hash ignores, so two runs differing by one spawn
//! look identical until the extra crate is destroyed (the shape of the Armedadillo TNT crate question).

use fixed::{Fx, WorldPos};
use game::overrides::apply_patches;
use game::replay::EventRecord;
use game::trace::{Bot, Trace, compare_runs, diff_runs, session_with};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
struct Config {
    crates: Vec<i32>,
}

#[derive(Clone, Debug, Serialize)]
struct State {
    x: i32,
    score: u32,
    crates: Vec<i32>,
}

struct Walk;

impl Game for Walk {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "toy-walk";
    const TICK_RATE: u32 = 60;

    fn init(config: &Config, _seed: u32) -> Result<State, ConfigError> {
        Ok(State {
            x: 0,
            score: 0,
            crates: config.crates.clone(),
        })
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.x += i32::from(inputs.players[0].axis[0]);
        let x = state.x;
        if let Some(i) = state.crates.iter().position(|c| *c == x) {
            state.crates.remove(i);
            state.score += 1;
            ctx.emit("destroy", x as u32, 1);
        }
    }

    // The crate list is left out on purpose: runs differ only once a crate is hit.
    fn hash(state: &State, h: &mut StateHasher) {
        h.write_i32(state.x);
        h.write_u32(state.score);
    }

    fn draw(_state: &State, _out: &mut DrawList) {}

    fn view(_state: &State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
}

fn right() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [1, 0];
    inputs
}

struct Walker;

impl Bot<Walk> for Walker {
    fn input(&mut self, _state: &State) -> Inputs {
        right()
    }
}

fn session(crates: &[i32]) -> game::session::Session<Walk> {
    let config = Config {
        crates: crates.to_vec(),
    };
    game::session::Session::<Walk>::new(config, 1, 60).unwrap()
}

fn trace(crates: &[i32], ticks: u32) -> Trace {
    let (mut s, mut t) = (session(crates), Trace::new(&["/score", "/x"]));
    t.run(&mut s, &mut Walker, ticks);
    t
}

#[test]
fn a_trace_records_hash_watches_and_events_for_every_tick() {
    let t = trace(&[2], 4);
    assert_eq!(t.ticks.len(), 4);
    assert_eq!(t.ticks[0].tick, 1);
    assert_eq!(t.ticks[3].tick, 4);
    assert_eq!(t.ticks[3].watched, vec![Some(json!(1)), Some(json!(4))]);
    assert_eq!(t.ticks[0].watched, vec![Some(json!(0)), Some(json!(1))]);
    let destroy = EventRecord {
        kind: "destroy".into(),
        id: 2,
        value: 1,
    };
    assert_eq!(t.ticks[1].events, vec![destroy]);
    assert!(t.ticks[0].events.is_empty());
    assert_eq!(t.first_event("destroy", None), Some(2));
    assert_eq!(t.first_event("destroy", Some(3)), None);
    assert_eq!(t.first_event("spawn", None), None);
}

#[test]
fn a_closure_is_a_bot() {
    let mut s = session(&[]);
    let mut t = Trace::new(&[]);
    t.run(&mut s, &mut |_: &State| right(), 3);
    assert_eq!(s.state().x, 3);
    assert_eq!(t.ticks.len(), 3);
}

#[test]
fn identical_runs_do_not_diverge() {
    let d = diff_runs(&trace(&[3], 10), &trace(&[3], 10));
    assert_eq!(d.first_divergent_tick, None);
    assert!(d.fields.is_empty());
}

#[test]
fn two_runs_differing_by_one_spawn_diverge_at_the_hit() {
    let d = diff_runs(&trace(&[5], 12), &trace(&[5, 7], 12));
    assert_eq!(d.first_divergent_tick, Some(7));
    let paths: Vec<&str> = d.fields.iter().map(|c| c.pointer.as_str()).collect();
    assert_eq!(paths, vec!["/score"]);
    assert_eq!(d.fields[0].base, Some(json!(1)));
    assert_eq!(d.fields[0].branch, Some(json!(2)));
    assert!(d.events_a.is_empty());
    assert_eq!(d.events_b.len(), 1);
    assert_eq!(d.events_b[0].kind, "destroy");
    assert!(d.summary().contains("tick 7"), "{}", d.summary());
}

#[test]
fn a_shorter_run_diverges_where_it_ends() {
    let d = diff_runs(&trace(&[], 10), &trace(&[], 12));
    assert_eq!(d.first_divergent_tick, Some(11));
    assert_eq!(d.lengths, (10, 12));
}

#[test]
fn compare_runs_stops_at_the_first_difference_with_the_full_state_diff() {
    let (mut a, mut b) = (session(&[5]), session(&[5, 7]));
    let d = compare_runs(&mut a, &mut Walker, &mut b, &mut Walker, 12)
        .unwrap()
        .expect("the runs differ");
    assert_eq!(d.tick, 7);
    assert_eq!((a.tick_index(), b.tick_index()), (7, 7));
    let paths: Vec<&str> = d.state.changes.iter().map(|c| c.pointer.as_str()).collect();
    assert_eq!(paths, vec!["/score"]);
    assert_eq!(d.events_b.len(), 1);
    assert_ne!(d.hash_a, d.hash_b);
    let same = compare_runs(
        &mut session(&[5]),
        &mut Walker,
        &mut session(&[5]),
        &mut Walker,
        12,
    );
    assert!(same.unwrap().is_none());
}

#[test]
fn patches_set_add_and_remove_without_editing_a_file() {
    let mut v = json!({"crates": [5, 9], "n": 1});
    let ops = ["/n=2", "+/crates/-=7", "+/crates/0=1", "-/crates/1"];
    apply_patches(&mut v, &ops.map(String::from)).unwrap();
    assert_eq!(v, json!({"crates": [1, 9, 7], "n": 2}));
    for bad in [
        "+/missing/-=1",
        "-/crates/9",
        "+/crates/9=1",
        "-/n/x",
        "+/n=zzz",
    ] {
        let mut v = json!({"crates": [5], "n": 1});
        assert!(apply_patches(&mut v, &[bad.to_string()]).is_err(), "{bad}");
    }
}

#[test]
fn the_crate_question_is_answered_by_one_comparison() {
    let base = Config { crates: vec![5] };
    let mut a = session_with::<Walk>(&base, &[], 1).unwrap();
    let mut b = session_with::<Walk>(&base, &["+/crates/-=7".to_string()], 1).unwrap();
    let d = compare_runs(&mut a, &mut Walker, &mut b, &mut Walker, 20)
        .unwrap()
        .unwrap();
    assert_eq!(d.tick, 7);
    assert!(d.events_b.iter().any(|e| e.kind == "destroy" && e.id == 7));
    assert!(session_with::<Walk>(&base, &["+/nope/-=1".to_string()], 1).is_err());
}

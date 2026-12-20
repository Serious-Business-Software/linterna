//! MD-7b, conformance test 10: a moment link carries a config, seed and inputs, never packs, so a run with content
//! is refused instead of becoming a link that replays without it (mods and runtime content contract, rule 17a).

use game::content::{ContentSet, Limits, Pack};
use game::moment::run_of;
use game::moment::{MomentError, MomentRun};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use serde::Serialize;

struct Counter;

#[derive(Clone, Serialize)]
struct CounterState {
    value: i64,
}

impl Game for Counter {
    type Config = i64;
    type State = CounterState;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 60;

    fn init(config: &i64, _: u32) -> Result<CounterState, ConfigError> {
        Ok(CounterState { value: *config })
    }

    fn tick(state: &mut CounterState, _: &Inputs, ctx: &mut TickCtx) {
        state.value += ctx
            .content()
            .json::<i64>("step.json")
            .ok()
            .flatten()
            .unwrap_or(1);
    }

    fn hash(state: &CounterState, h: &mut StateHasher) {
        h.write_u32(state.value as u32);
    }

    fn draw(_: &CounterState, _: &mut DrawList) {}

    fn view(_: &CounterState) -> View {
        View {
            center: WorldPos::default(),
            half_height: game::Fx::ONE,
        }
    }
}

fn with_content() -> Session<Counter> {
    let json = r#"{"format":1,"id":"steps","version":"1.0.0","game":"counter","title":"T"}"#;
    let files = vec![("step.json".to_string(), b"4".to_vec())];
    let pack = Pack::from_files("steps", json.as_bytes(), files, &Limits::DEFAULT).unwrap();
    let set = ContentSet::new("counter", vec![pack], &Limits::DEFAULT).unwrap();
    let mut s = Session::<Counter>::with_content(0, 1, None, set, 32).unwrap();
    for _ in 0..10 {
        s.step(&Inputs::default());
    }
    s
}

#[test]
fn a_run_with_content_never_becomes_a_link() {
    let s = with_content();
    assert_eq!(run_of(&s).err(), Some(MomentError::Content));
    let replay = serde_json::to_string(&s.record()).unwrap();
    assert_eq!(
        MomentRun::from_json(&replay).err(),
        Some(MomentError::Content)
    );
    assert_eq!(
        MomentError::Content.to_string(),
        "moment links cannot carry content packs yet"
    );
}

#[test]
fn a_run_without_content_still_makes_the_same_link() {
    let mut s = Session::<Counter>::new(0, 1, 32).unwrap();
    for _ in 0..10 {
        s.step(&Inputs::default());
    }
    let (run, _) = run_of(&s).unwrap();
    assert_eq!(run, MomentRun::from_replay(&s.record()));
    let replay = serde_json::to_string(&s.record()).unwrap();
    assert_eq!(MomentRun::from_json(&replay).unwrap(), run);
}

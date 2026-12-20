//! MD-7b, conformance test 10a: replay queries and bug-report reproduction run a replay with content when given its
//! library, and refuse it with the needs-content sentence without one (mods and runtime content contract, rules 15
//! and 17).

use game::content::{ContentLibrary, ContentSet, Limits, Pack};
use game::query::{self, Condition, QueryError};
use game::repro::{self, BugBundle, Reproduction};
use game::session::{Session, SessionError};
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

fn pack() -> Pack {
    let json = r#"{"format":1,"id":"steps","version":"1.0.0","game":"counter","title":"T"}"#;
    let files = vec![("step.json".to_string(), b"4".to_vec())];
    Pack::from_files("steps", json.as_bytes(), files, &Limits::DEFAULT).unwrap()
}

fn played() -> Session<Counter> {
    let set = ContentSet::new("counter", vec![pack()], &Limits::DEFAULT).unwrap();
    let mut s = Session::<Counter>::with_content(0, 1, None, set, 32).unwrap();
    for _ in 0..10 {
        s.step(&Inputs::default());
    }
    s
}

fn needs_content(e: &dyn std::fmt::Display) -> bool {
    e.to_string()
        .contains("the replay needs content that is not loaded: pack steps 1.0.0")
}

#[test]
fn queries_run_a_content_replay_with_its_library() {
    let replay = played().record();
    let mut library = ContentLibrary::new();
    library.add(pack());
    let past = Condition::parse("/value >= 20").unwrap();
    assert_eq!(
        query::first_tick_in::<Counter>(&replay, &past, &library).unwrap(),
        Some(5)
    );
    assert_eq!(
        query::spans_in::<Counter>(&replay, &past, &library).unwrap(),
        vec![5..=10]
    );
    assert_eq!(
        query::count_in::<Counter>(&replay, &past, &library).unwrap(),
        6
    );
    let err = query::first_tick::<Counter>(&replay, &past).unwrap_err();
    assert!(
        matches!(err, QueryError::Session(SessionError::Content(_))),
        "{err}"
    );
    assert!(needs_content(&err), "{err}");
    assert!(query::count::<Counter>(&replay, &past).is_err());
}

#[test]
fn bug_reports_reproduce_with_their_library() {
    let bundle = BugBundle::of(&played(), None).unwrap();
    let mut library = ContentLibrary::new();
    library.add(pack());
    match repro::reproduce_in::<Counter>(&bundle, &library).unwrap() {
        Reproduction::Reproduced(s) => assert_eq!(s.state().value, 40),
        Reproduction::Diverged(d) => panic!("diverged at {}", d.tick),
    }
    assert_eq!(
        repro::session_at_in::<Counter>(&bundle, &library)
            .unwrap()
            .state()
            .value,
        40
    );
    let err = repro::reproduce::<Counter>(&bundle).err().unwrap();
    assert!(needs_content(&err), "{err}");
    let err = repro::session_at::<Counter>(&bundle).err().unwrap();
    assert!(needs_content(&err), "{err}");
}

//! `state ""` summarizes object roots (top-level keys) and array roots (length) instead of
//! serializing the entire state value before the 512-character output cap, while sub-pointers
//! and scalar roots still print their JSON values.

use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::console::{ConsoleTarget, DevConsole};
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
struct BigObjectState {
    alpha: String,
    beta: u32,
}

struct BigObjectGame;

impl Game for BigObjectGame {
    type Config = ();
    type State = BigObjectState;
    const NAME: &'static str = "big-object-state-test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(BigObjectState {
            alpha: "x".repeat(20_000),
            beta: 42,
        })
    }
    fn tick(_state: &mut Self::State, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Self::State, _h: &mut StateHasher) {}
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(10),
        }
    }
}

struct ArrayRootGame;

impl Game for ArrayRootGame {
    type Config = ();
    type State = Vec<u32>;
    const NAME: &'static str = "array-root-state-test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok((0..500).collect())
    }
    fn tick(_state: &mut Self::State, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Self::State, _h: &mut StateHasher) {}
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(10),
        }
    }
}

struct ScalarRootGame;

impl Game for ScalarRootGame {
    type Config = ();
    type State = u32;
    const NAME: &'static str = "scalar-root-state-test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(1234)
    }
    fn tick(_state: &mut Self::State, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Self::State, _h: &mut StateHasher) {}
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(10),
        }
    }
}

#[test]
fn state_root_summarizes_object_keys_and_array_length_without_dumping_values() {
    let mut console = DevConsole::new(true);
    let mut overlay = DebugOverlay::new(false, true);
    let profiler = Profiler::new();

    // Object root prints top-level keys only (never dumps the 20,000-char alpha string).
    let obj_session = Session::<BigObjectGame>::new((), 1, 60).unwrap();
    console.execute(
        "state \"\"",
        &obj_session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    let obj_line = console.output().back().unwrap().clone();
    assert!(
        obj_line.contains("2 keys"),
        "expected key count: {obj_line}"
    );
    assert!(obj_line.contains("\"alpha\""), "missing alpha: {obj_line}");
    assert!(obj_line.contains("\"beta\""), "missing beta: {obj_line}");
    assert!(
        !obj_line.contains("xxxx"),
        "object root must not serialize field values: {obj_line}"
    );

    // Sub-pointer still returns the actual field value.
    console.execute(
        "state /beta",
        &obj_session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "42");

    // Array root prints length without dumping elements.
    let arr_session = Session::<ArrayRootGame>::new((), 1, 60).unwrap();
    console.execute(
        "state \"\"",
        &arr_session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    let arr_line = console.output().back().unwrap().clone();
    assert!(
        arr_line.contains("array") && arr_line.contains("500"),
        "expected array length summary: {arr_line}"
    );
    assert!(
        !arr_line.contains("[0,1,2"),
        "array root must not serialize all elements: {arr_line}"
    );

    // Sub-pointer into array still works.
    console.execute(
        "state /499",
        &arr_session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "499");

    // Scalar root still prints its JSON value directly.
    let scalar_session = Session::<ScalarRootGame>::new((), 1, 60).unwrap();
    console.execute(
        "state \"\"",
        &scalar_session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "1234");
}

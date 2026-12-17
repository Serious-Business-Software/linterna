//! `state ""` summarizes tuple roots and enum variant roots one level deep too (QW2-5b): a tuple root counts its
//! items and a variant with data is an object of one key, its name, and neither serializes what it holds.

use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::console::{ConsoleTarget, DevConsole};
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;
use serde::{Serialize, Serializer};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How often a `Tripwire<N>` was serialized, per `N`, so the tests can run at once.
static TRIPPED: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

#[derive(Clone, Debug)]
struct Tripwire<const N: usize>;

impl<const N: usize> Serialize for Tripwire<N> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        TRIPPED[N].fetch_add(1, Ordering::SeqCst);
        serializer.serialize_u32(7)
    }
}

#[derive(Clone, Debug, Serialize)]
enum Mode {
    Idle,
    Moving { speed: u32 },
}

#[derive(Clone, Debug, Serialize)]
enum Phase {
    Paused(Tripwire<0>),
    Running(Tripwire<0>, Tripwire<0>),
    Over { score: Tripwire<0> },
}

struct Wrapped<S>(S);

trait Make: Clone + std::fmt::Debug + Serialize + 'static {
    fn make() -> Self;
}

impl<S: Make> Game for Wrapped<S> {
    type Config = ();
    type State = S;
    const NAME: &'static str = "state-root-variants";
    const TICK_RATE: u32 = 60;
    fn init(_config: &(), _seed: u32) -> Result<S, ConfigError> {
        Ok(S::make())
    }
    fn tick(_state: &mut S, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &S, _h: &mut StateHasher) {}
    fn draw(_state: &S, _out: &mut DrawList) {}
    fn view(_state: &S) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(10),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
struct Roots(Vec<Tripwire<1>>, Option<Mode>, Mode, Mode, Option<u8>, f32);

impl Make for Roots {
    fn make() -> Roots {
        Roots(
            vec![Tripwire; 4],
            Some(Mode::Moving { speed: 3 }),
            Mode::Idle,
            Mode::Moving { speed: 9 },
            None,
            1.5,
        )
    }
}

impl Make for Phase {
    fn make() -> Phase {
        Phase::Paused(Tripwire)
    }
}

#[derive(Clone, Debug, Serialize)]
struct Pair(Phase, Phase);

impl Make for Pair {
    fn make() -> Pair {
        Pair(
            Phase::Running(Tripwire, Tripwire),
            Phase::Over { score: Tripwire },
        )
    }
}

fn root_line<G: Game>(session: &Session<G>) -> String {
    let mut console = DevConsole::new(true);
    let mut overlay = DebugOverlay::new(false, true);
    console.execute(
        "state \"\"",
        session,
        &mut overlay,
        &Profiler::new(),
        ConsoleTarget::Desktop,
    );
    console.output().back().unwrap().clone()
}

#[test]
fn variant_roots_name_their_variant_without_serializing_its_data() {
    let session = Session::<Wrapped<Phase>>::new((), 1, 60).unwrap();
    TRIPPED[0].store(0, Ordering::SeqCst);
    assert_eq!(root_line(&session), r#"object (1 key): "Paused""#);
    assert_eq!(TRIPPED[0].load(Ordering::SeqCst), 0);
    let pair = Session::<Wrapped<Pair>>::new((), 1, 60).unwrap();
    TRIPPED[0].store(0, Ordering::SeqCst);
    assert_eq!(root_line(&pair), "array (2 items)");
    assert_eq!(TRIPPED[0].load(Ordering::SeqCst), 0);
}

#[test]
fn other_roots_summarize_like_their_json() {
    let session = Session::<Wrapped<Roots>>::new((), 1, 60).unwrap();
    TRIPPED[1].store(0, Ordering::SeqCst);
    assert_eq!(root_line(&session), "array (6 items)");
    assert_eq!(TRIPPED[1].load(Ordering::SeqCst), 0);
    // Sub-pointers still print values, built only for the part they name.
    let mut console = DevConsole::new(true);
    let mut overlay = DebugOverlay::new(false, true);
    for (pointer, want) in [
        ("/1", r#"{"Moving":{"speed":3}}"#),
        ("/2", r#""Idle""#),
        ("/4", "null"),
        ("/5", "1.5"),
    ] {
        console.execute(
            &format!("state {pointer}"),
            &session,
            &mut overlay,
            &Profiler::new(),
            ConsoleTarget::Desktop,
        );
        assert_eq!(console.output().back().unwrap(), want, "{pointer}");
    }
}

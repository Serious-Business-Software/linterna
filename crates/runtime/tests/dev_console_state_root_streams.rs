//! `state ""` summarizes the root by walking the state's serialization one level deep (QW2-5a): field values are
//! never serialized, keys stop being collected once the line is full, and an array root counts its items.

use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::console::{ConsoleTarget, DevConsole};
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;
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
struct Root {
    zeta: Tripwire<0>,
    alpha: Vec<Tripwire<0>>,
    many: BTreeMap<u32, Tripwire<0>>,
}

fn view() -> View {
    View {
        center: fixed::WorldPos::default(),
        half_height: fixed::Fx::from_int(10),
    }
}

struct Wrapped<S>(S);

trait Make: Clone + std::fmt::Debug + Serialize + 'static {
    fn make() -> Self;
}

impl<S: Make> Game for Wrapped<S> {
    type Config = ();
    type State = S;
    const NAME: &'static str = "state-root-streams";
    const TICK_RATE: u32 = 60;
    fn init(_config: &(), _seed: u32) -> Result<S, ConfigError> {
        Ok(S::make())
    }
    fn tick(_state: &mut S, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &S, _h: &mut StateHasher) {}
    fn draw(_state: &S, _out: &mut DrawList) {}
    fn view(_state: &S) -> View {
        view()
    }
}

impl Make for Root {
    fn make() -> Root {
        Root {
            zeta: Tripwire,
            alpha: vec![Tripwire; 3],
            many: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
struct BigMap(BTreeMap<String, Tripwire<0>>);

impl Make for BigMap {
    fn make() -> BigMap {
        BigMap(
            (0..10_000)
                .map(|i| (format!("key{i:05}"), Tripwire))
                .collect(),
        )
    }
}

#[derive(Clone, Debug, Serialize)]
struct List(Vec<Tripwire<1>>);

impl Make for List {
    fn make() -> List {
        List(vec![Tripwire; 4])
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
fn object_roots_list_keys_in_order_without_serializing_values() {
    let session = Session::<Wrapped<Root>>::new((), 1, 60).unwrap();
    TRIPPED[0].store(0, Ordering::SeqCst);
    let line = root_line(&session);
    assert_eq!(line, r#"object (3 keys): "zeta", "alpha", "many""#);
    assert_eq!(
        TRIPPED[0].load(Ordering::SeqCst),
        0,
        "no value was serialized"
    );

    let big = Session::<Wrapped<BigMap>>::new((), 1, 60).unwrap();
    TRIPPED[0].store(0, Ordering::SeqCst);
    let line = root_line(&big);
    assert!(
        line.starts_with(r#"object (10000 keys): "key00000", "key00001""#),
        "{line}"
    );
    assert!(line.chars().count() <= 512, "{}", line.chars().count());
    assert_eq!(TRIPPED[0].load(Ordering::SeqCst), 0);
}

#[test]
fn array_roots_count_items_without_serializing_them() {
    let session = Session::<Wrapped<List>>::new((), 1, 60).unwrap();
    TRIPPED[1].store(0, Ordering::SeqCst);
    assert_eq!(root_line(&session), "array (4 items)");
    assert_eq!(TRIPPED[1].load(Ordering::SeqCst), 0);
    // Sub-pointers still print values.
    let mut console = DevConsole::new(true);
    let mut overlay = DebugOverlay::new(false, true);
    console.execute(
        "state /0",
        &session,
        &mut overlay,
        &Profiler::new(),
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "7");
}

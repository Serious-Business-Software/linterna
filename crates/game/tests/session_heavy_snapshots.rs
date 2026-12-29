//! A session keeps fewer snapshots when they are heavy, by what the game says each holds that the one before does not.

use fixed::StateHash;
use game::session::Session;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use std::collections::BTreeMap;
use std::sync::Arc;

const MB: u64 = 1 << 20;

/// Pieces of ground, each as heavy as it says. Every tick digs one.
#[derive(Clone, serde::Serialize)]
struct Heavy {
    #[serde(skip)]
    pieces: BTreeMap<u32, Arc<u64>>,
    bytes: u64,
    dug: u32,
    places: u32,
}

fn beside(state: &Heavy, previous: &Heavy) -> u64 {
    let shared = |at: &u32, piece: &Arc<u64>| {
        let old = previous.pieces.get(at);
        old.is_some_and(|old| Arc::ptr_eq(old, piece))
    };
    let own = state.pieces.iter().filter(|(at, piece)| !shared(at, piece));
    own.map(|(_, piece)| **piece).sum()
}

#[derive(Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct Dig {
    bytes: u64,
    /// Digs come back to the same place after this many.
    places: u32,
}

struct Digger;

impl Game for Digger {
    type Config = Dig;
    type State = Heavy;
    const NAME: &'static str = "digger";
    const TICK_RATE: u32 = 60;
    fn init(config: &Dig, _seed: u32) -> Result<Heavy, ConfigError> {
        Ok(Heavy {
            pieces: BTreeMap::new(),
            bytes: config.bytes,
            dug: 0,
            places: config.places,
        })
    }
    fn tick(state: &mut Heavy, _inputs: &Inputs, _ctx: &mut TickCtx) {
        let place = state.dug % state.places;
        state.pieces.insert(place, Arc::new(state.bytes));
        state.dug += 1;
    }
    fn hash(state: &Heavy, h: &mut StateHasher) {
        h.write_u32(state.dug);
        h.write_u32(state.pieces.len() as u32);
    }
    fn snapshot_bytes(state: &Heavy, previous: &Heavy) -> u64 {
        beside(state, previous)
    }
}

fn run(
    dig: Dig,
    ticks: u32,
    mut each: impl FnMut(&Session<Digger>),
) -> (Session<Digger>, Vec<StateHash>) {
    let mut session = Session::<Digger>::new(dig, 1, 1).unwrap();
    let step = |_| {
        let hash = session.step(&Inputs::default());
        each(&session);
        hash
    };
    let hashes = (0..ticks).map(step).collect();
    (session, hashes)
}

#[test]
fn ground_dug_again_and_again_is_thinned() {
    // Two megabytes a tick, always in the same place: 65 snapshots would hold 128.
    let dig = Dig {
        bytes: 2 * MB,
        places: 1,
    };
    let mut fewest = usize::MAX;
    let (mut session, hashes) = run(dig, 500, |s| {
        assert!(s.snapshot_bytes() <= 64 * MB, "{}", s.snapshot_bytes());
        // Each snapshot but the first holds its own two.
        assert_eq!(s.snapshot_bytes(), (s.snapshot_count() as u64 - 1) * 2 * MB);
        if s.tick_index() > 40 {
            fewest = fewest.min(s.snapshot_count());
        }
    });
    assert!(fewest >= 16, "{fewest}");
    for tick in [1, 33, 257, 499, 500] {
        assert_eq!(session.seek(tick).unwrap(), hashes[tick as usize - 1]);
    }
}

#[test]
fn ground_that_is_all_new_is_not_thinned_away() {
    // Three megabytes a tick, each in a new place. Every later snapshot holds all of it, so dropping frees little.
    let dig = Dig {
        bytes: 3 * MB,
        places: u32::MAX,
    };
    let (mut thinned, mut last) = (Vec::new(), 1);
    run(dig, 60, |s| {
        if s.snapshot_count() < last {
            thinned.push(s.tick_index());
        }
        last = s.snapshot_count();
    });
    // First past 64 MB, and then only each time the sum has grown by a quarter, not at every snapshot.
    assert_eq!(thinned[0], 22);
    assert!((2..=6).contains(&thinned.len()), "{thinned:?}");
    let far = thinned.windows(2).all(|w| w[1] - w[0] >= 5);
    assert!(far, "{thinned:?}");
    assert!(last >= 2);
}

#[test]
fn sums_follow_what_is_kept() {
    let dig = Dig {
        bytes: MB,
        places: 7,
    };
    let (mut session, _) = run(dig, 63, |_| ());
    // Without thinning every snapshot adds the one piece of its tick.
    assert_eq!(session.snapshot_bytes(), 63 * MB);
    let whole = session.snapshot_count();
    session.step(&Inputs::default());
    session.step(&Inputs::default());
    // Now each of those kept holds two pieces that the one before it does not.
    assert!(session.snapshot_count() < whole);
    let pairs = session.snapshot_count() as u64 - 1;
    assert_eq!(session.snapshot_bytes(), 2 * pairs * MB);
    // Going back and playing on drops the snapshots of the old future, and what they weighed.
    session.seek(10).unwrap();
    session.step(&Inputs::default());
    assert_eq!(session.snapshot_count(), 6);
    assert_eq!(session.snapshot_bytes(), 10 * MB);
}

#[test]
fn an_edit_of_the_state_stays_when_it_is_heavy() {
    let dig = Dig {
        bytes: 9 * MB,
        places: 3,
    };
    for ticks in 1..30 {
        let (mut session, _) = run(dig.clone(), ticks, |_| ());
        session.with_state(|state| state.dug = 1_000);
        let edited = session.hash();
        session.step(&Inputs::default());
        assert_eq!(session.seek(ticks).unwrap(), edited, "after {ticks}");
    }
}

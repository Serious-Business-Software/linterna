//! A save made in parts while the session plays on is the save of the moment it was begun, and loads like any other.

use game::save::{Draft, SaveError, SaveFile, SaveGame};
use game::session::Session;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Walk {
    /// Not in the order of the alphabet, and with a name that the document has too.
    steps: u32,
    state: Vec<[i32; 2]>,
    names: BTreeMap<u8, String>,
    #[serde(skip)]
    forgotten: u32,
}

/// `LOSSY` has a field that is not saved, and hashes it.
struct Walker<const LOSSY: bool>;

impl<const LOSSY: bool> Game for Walker<LOSSY> {
    type Config = u32;
    type State = Walk;
    const NAME: &'static str = "walker";
    const TICK_RATE: u32 = 60;
    fn init(_: &u32, _: u32) -> Result<Walk, ConfigError> {
        Ok(Walk::default())
    }
    fn tick(walk: &mut Walk, _: &Inputs, _: &mut TickCtx) {
        walk.steps += 1;
        walk.state.push([walk.steps as i32, -7]);
        let name = "\"state\":null},{\u{e9}\n";
        walk.names.insert(walk.steps as u8, name.into());
        walk.forgotten += 1;
    }
    fn hash(walk: &Walk, h: &mut StateHasher) {
        h.write_u32(walk.steps);
        h.write_u32(if LOSSY { walk.forgotten } else { 0 });
        walk.state
            .iter()
            .flatten()
            .for_each(|v| h.write_u32(*v as u32));
    }
}

impl<const LOSSY: bool> SaveGame for Walker<LOSSY> {
    const GAME_VERSION: &'static str = "1.2.3";
    const STATE_VERSION: u32 = 4;
    fn label(walk: &Walk) -> String {
        format!("step {}", walk.steps)
    }
}

fn walked<const LOSSY: bool>(ticks: u32) -> Session<Walker<LOSSY>> {
    let mut session = Session::new(8, 21, 0).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session
}

fn finish<G: SaveGame>(mut draft: Draft<G>) -> Result<String, SaveError> {
    loop {
        if let Some(text) = draft.go_on()? {
            return Ok(text);
        }
    }
}

#[test]
fn a_draft_is_the_save_of_its_moment() {
    let mut session = walked::<false>(5);
    let at_once = SaveFile::of(&session, 77).unwrap();
    let mut draft = Draft::new(&session, 77);
    assert_eq!(draft.size(), 0);
    assert_eq!(draft.go_on(), Ok(None));
    assert!(draft.size() > 200);
    session.step(&Inputs::default());
    let text = finish(draft).unwrap();
    let file = SaveFile::from_json(&text).unwrap();
    assert_eq!(
        file, at_once,
        "the same document but for the order of its fields"
    );
    let loaded = file.into_session::<Walker<false>>(0).unwrap();
    assert_eq!(
        (loaded.tick_index(), loaded.hash()),
        (5, walked::<false>(5).hash())
    );
}

#[test]
fn a_state_that_would_not_load_is_refused() {
    let session = walked::<true>(2);
    let refused = SaveFile::of(&session, 0).unwrap_err();
    assert_eq!(finish(Draft::new(&session, 0)), Err(refused));
}

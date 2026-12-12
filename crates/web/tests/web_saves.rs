//! The browser keeps a game's save slots in `localStorage`, one entry per slot named
//! `linterna.save.<game>.<slot>`, and leaves every other entry alone.

use std::collections::BTreeMap;

use fixed::Fx;
use game::save::{SaveError, SaveGame, Saves};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use serde::{Deserialize, Serialize};
use web::saves::{WebSaves, save_key};
use web::settings::Storage;

#[derive(Clone, Serialize, Deserialize)]
struct Steps(u32);

struct Walker;

impl Game for Walker {
    type Config = ();
    type State = Steps;
    const NAME: &'static str = "walker";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<Steps, ConfigError> {
        Ok(Steps(0))
    }

    fn tick(state: &mut Steps, _inputs: &Inputs, ctx: &mut TickCtx) {
        state.0 += 1 + ctx.rand(0, 0) % 4;
    }

    fn hash(state: &Steps, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn draw(_state: &Steps, _out: &mut DrawList) {}

    fn view(_state: &Steps) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

impl SaveGame for Walker {}

#[derive(Clone, Default)]
struct FakeStorage {
    entries: BTreeMap<String, String>,
    full: bool,
}

impl Storage for FakeStorage {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.entries.get(key).cloned())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if self.full {
            return Err("quota exceeded".into());
        }
        self.entries.insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> Result<bool, String> {
        Ok(self.entries.remove(key).is_some())
    }

    fn keys(&self) -> Result<Vec<String>, String> {
        Ok(self.entries.keys().cloned().collect())
    }
}

/// Storage written before saves existed: it can only get and set.
#[derive(Default)]
struct OldStorage(BTreeMap<String, String>);

impl Storage for OldStorage {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.0.get(key).cloned())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.0.insert(key.to_owned(), value.to_owned());
        Ok(())
    }
}

fn played(ticks: u32) -> Session<Walker> {
    let mut session = Session::<Walker>::from_json(serde_json::json!(null), 5, 60).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session
}

#[test]
fn slots_live_in_their_own_entries_and_play_on() {
    let mut storage = FakeStorage::default();
    storage
        .entries
        .insert("linterna.controls".into(), "{}".into());
    storage
        .entries
        .insert("linterna.save.walker-two.quick".into(), "other game".into());
    storage
        .entries
        .insert("linterna.save.walker.Bad.Name".into(), "not a slot".into());
    let mut saves = Saves::<Walker, _>::new(WebSaves::new(storage, Walker::NAME));
    saves.save("quick", &played(40), 7).unwrap();
    saves.save("slot-1", &played(10), 8).unwrap();
    assert_eq!(save_key("walker", "quick"), "linterna.save.walker.quick");
    assert!(
        saves
            .store()
            .storage()
            .entries
            .contains_key("linterna.save.walker.quick")
    );

    let names: Vec<String> = saves
        .list()
        .unwrap()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["quick", "slot-1"]);

    let mut loaded = saves.load("quick", 60).unwrap();
    let mut full = played(40);
    for _ in 0..30 {
        assert_eq!(
            loaded.step(&Inputs::default()),
            full.step(&Inputs::default())
        );
    }

    assert!(saves.delete("quick").unwrap());
    assert!(!saves.delete("quick").unwrap());
    let entries = &saves.store().storage().entries;
    assert_eq!(
        entries.get("linterna.controls").map(String::as_str),
        Some("{}")
    );
    assert!(entries.contains_key("linterna.save.walker-two.quick"));
    assert!(entries.contains_key("linterna.save.walker.Bad.Name"));
    assert!(!entries.contains_key("linterna.save.walker.quick"));
}

#[test]
fn a_full_storage_keeps_the_previous_save() {
    let mut saves = Saves::<Walker, _>::new(WebSaves::new(FakeStorage::default(), Walker::NAME));
    saves.save("quick", &played(10), 0).unwrap();
    saves.store_mut().storage_mut().full = true;
    assert_eq!(
        saves.save("quick", &played(20), 0).err(),
        Some(SaveError::Store("quota exceeded".into()))
    );
    assert_eq!(saves.info("quick").unwrap().tick, 10);
}

#[test]
fn storage_that_cannot_list_or_remove_says_so() {
    let mut saves = Saves::<Walker, _>::new(WebSaves::new(OldStorage::default(), Walker::NAME));
    saves.save("quick", &played(3), 0).unwrap();
    assert_eq!(saves.load("quick", 60).unwrap().tick_index(), 3);
    assert!(matches!(saves.list(), Err(SaveError::Store(_))));
    assert!(matches!(saves.delete("quick"), Err(SaveError::Store(_))));
}

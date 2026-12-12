mod keeper;

use game::save::{MemoryStore, SaveError, SaveStore, Saves, valid_slot};
use game::session::Session;
use keeper::{Keeper, KeeperConfig, input_at};

fn played(ticks: u32) -> Session<Keeper> {
    let mut s = Session::<Keeper>::new(KeeperConfig { step: 1 }, 3, 16).unwrap();
    for t in 0..ticks {
        s.step(&input_at(t));
    }
    s
}

/// A store whose writes fail once `fail` is set, as a full disk or a crash before the rename would.
#[derive(Default)]
struct Flaky {
    inner: MemoryStore,
    fail: bool,
}

impl SaveStore for Flaky {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        self.inner.read(slot)
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        if self.fail {
            return Err("disk full".into());
        }
        self.inner.write(slot, text)
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.inner.remove(slot)
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        self.inner.slots()
    }
}

#[test]
fn save_load_list_and_delete_by_name() {
    let mut saves = Saves::<Keeper, _>::new(MemoryStore::default());
    let info = saves.save("slot-1", &played(40), 7_000).unwrap();
    assert_eq!(
        (info.slot.as_str(), info.tick, info.saved_at_ms),
        ("slot-1", 40, 7_000)
    );
    saves.save("quick", &played(90), 9_000).unwrap();
    let listed = saves.list().unwrap();
    let names: Vec<_> = listed.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["quick", "slot-1"]);
    assert_eq!(listed[0].1.as_ref().unwrap().tick, 90);
    assert_eq!(saves.info("slot-1").unwrap(), info);

    let mut loaded = saves.load("slot-1", 8).unwrap();
    let mut full = played(40);
    assert_eq!(loaded.hash(), full.hash());
    for t in 40..100 {
        assert_eq!(loaded.step(&input_at(t)), full.step(&input_at(t)));
    }

    assert_eq!(saves.delete("slot-1"), Ok(true));
    assert_eq!(saves.delete("slot-1"), Ok(false));
    assert_eq!(
        saves.load("slot-1", 8).err(),
        Some(SaveError::NotFound("slot-1".into()))
    );
    assert_eq!(saves.list().unwrap().len(), 1);
}

#[test]
fn saving_again_replaces_the_slot() {
    let mut saves = Saves::<Keeper, _>::new(MemoryStore::default());
    saves.save("a", &played(10), 1).unwrap();
    saves.save("a", &played(20), 2).unwrap();
    assert_eq!(saves.load("a", 8).unwrap().tick_index(), 20);
    assert_eq!(saves.list().unwrap().len(), 1);
}

#[test]
fn a_failed_write_keeps_the_previous_save() {
    let mut saves = Saves::<Keeper, _>::new(Flaky::default());
    saves.save("a", &played(10), 1).unwrap();
    saves.store_mut().fail = true;
    assert_eq!(
        saves.save("a", &played(30), 2).err(),
        Some(SaveError::Store("disk full".into()))
    );
    assert_eq!(saves.load("a", 8).unwrap().tick_index(), 10);
}

#[test]
fn a_damaged_save_is_listed_with_its_error() {
    let mut saves = Saves::<Keeper, _>::new(MemoryStore::default());
    saves.save("good", &played(10), 1).unwrap();
    saves
        .store_mut()
        .write("bad", "{\"format\":\"linterna-save\"")
        .unwrap();
    let listed = saves.list().unwrap();
    assert_eq!(listed[0].0, "bad");
    assert!(matches!(listed[0].1, Err(SaveError::Corrupt(_))));
    assert!(listed[1].1.is_ok());
    assert!(matches!(saves.load("bad", 8), Err(SaveError::Corrupt(_))));
}

#[test]
fn slot_names_are_checked_and_engine_slots_hidden() {
    let long = "x".repeat(41);
    for good in ["a", "quick", "slot-1", "z_9", "com", "com10", &long[1..]] {
        assert!(valid_slot(good), "{good}");
    }
    let bad_names = [
        "",
        "a b",
        "../x",
        "a.json",
        "é",
        "Quick",
        "con",
        "nul",
        "com1",
        "lpt9",
        &long,
        "linterna-cloud",
    ];
    for bad in bad_names {
        assert!(!valid_slot(bad), "{bad}");
    }
    let mut saves = Saves::<Keeper, _>::new(MemoryStore::default());
    for bad in ["", "../x", "linterna-cloud"] {
        assert_eq!(
            saves.save(bad, &played(1), 0).err(),
            Some(SaveError::BadSlotName)
        );
        assert_eq!(saves.load(bad, 8).err(), Some(SaveError::BadSlotName));
        assert_eq!(saves.delete(bad), Err(SaveError::BadSlotName));
    }
    saves.store_mut().write("linterna-cloud", "{}").unwrap();
    saves.store_mut().write("../x", "{}").unwrap();
    assert!(saves.list().unwrap().is_empty());
}

#[test]
fn another_games_save_in_the_store_is_named() {
    let mut saves = Saves::<Keeper, _>::new(MemoryStore::default());
    let mut other = game::save::SaveFile::of(&played(5), 0).unwrap();
    other.game = "other".into();
    let other = other.to_json();
    saves.store_mut().write("x", &other).unwrap();
    assert!(matches!(saves.info("x"), Err(SaveError::WrongGame { .. })));
}

//! Profile stores (E4 rules 6 and 18): one document per game, replaced whole, unreadable saves set aside without
//! ever replacing an older set-aside, and storage that cannot be read told apart from a save that is not text.

use runtime::launch::{MemoryProfile, ProfileStore, SlotProfile, profile_slot};
use runtime::saves::SaveSlots;
use std::path::PathBuf;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("linterna-profile-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn store(&self, game: &str) -> SlotProfile {
        SlotProfile::new(SaveSlots::in_dir(self.0.join("saves")), game)
    }

    fn file(&self, slot: &str) -> PathBuf {
        self.0.join("saves").join(format!("{slot}.json"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn slot_names_are_per_game_and_safe() {
    assert_eq!(profile_slot("kat-vs-cat"), "linterna-profile-kat-vs-cat");
    assert_eq!(profile_slot("Kat vs Cat!"), "linterna-profile-Kat_vs_Cat_");
    assert_eq!(profile_slot("../up"), "linterna-profile-___up");
    assert_ne!(profile_slot("pong"), profile_slot("lantern"));
}

#[test]
fn a_slot_profile_round_trips_and_keeps_games_apart() {
    let scratch = Scratch::new("round-trip");
    let mut kat = scratch.store("kat");
    assert_eq!(kat.load(), Ok(None));
    kat.save(r#"{"best":3}"#).unwrap();
    assert_eq!(kat.load(), Ok(Some(Ok(r#"{"best":3}"#.to_string()))));
    assert_eq!(kat.path(), scratch.file("linterna-profile-kat"));
    assert_eq!(scratch.store("pong").load(), Ok(None));
    kat.save(r#"{"best":4}"#).unwrap();
    assert_eq!(
        scratch.store("kat").load(),
        Ok(Some(Ok(r#"{"best":4}"#.to_string())))
    );
    let leftovers: Vec<_> = std::fs::read_dir(scratch.0.join("saves"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(leftovers, vec!["linterna-profile-kat.json".to_string()]);
}

#[test]
fn empty_saves_are_nothing_and_bytes_that_are_not_text_are_unreadable() {
    let scratch = Scratch::new("not-text");
    let store = scratch.store("kat");
    std::fs::create_dir_all(scratch.0.join("saves")).unwrap();
    std::fs::write(store.path(), b"").unwrap();
    assert_eq!(store.load(), Ok(None));
    std::fs::write(store.path(), [0xff, 0xfe, b'{']).unwrap();
    assert!(matches!(store.load(), Ok(Some(Err(_)))));
}

#[test]
fn storage_that_cannot_be_read_is_an_error() {
    let scratch = Scratch::new("unreadable-storage");
    let store = scratch.store("kat");
    std::fs::create_dir_all(store.path()).unwrap();
    assert!(store.load().is_err());
}

#[test]
fn set_asides_never_replace_older_ones() {
    let scratch = Scratch::new("aside");
    let mut store = scratch.store("kat");
    store.set_aside().unwrap();
    store.save("first broken").unwrap();
    store.set_aside().unwrap();
    assert_eq!(store.load(), Ok(None));
    store.save("second broken").unwrap();
    store.set_aside().unwrap();
    store.save("third broken").unwrap();
    store.set_aside().unwrap();
    let read = |slot: &str| std::fs::read_to_string(scratch.file(slot)).unwrap();
    assert_eq!(read("linterna-profile-kat-unreadable"), "first broken");
    assert_eq!(read("linterna-profile-kat-unreadable-2"), "second broken");
    assert_eq!(read("linterna-profile-kat-unreadable-3"), "third broken");
    assert!(!scratch.file("linterna-profile-kat").exists());
}

#[test]
fn the_memory_store_injects_every_failure() {
    let mut store = MemoryProfile::default();
    assert_eq!(store.load(), Ok(None));
    store.save("{}").unwrap();
    assert_eq!((store.writes, store.load()), (1, Ok(Some(Ok("{}".into())))));
    store.text = Some(vec![0xff]);
    assert!(matches!(store.load(), Ok(Some(Err(_)))));
    store.set_aside().unwrap();
    store.save("{}").unwrap();
    store.set_aside().unwrap();
    assert_eq!(store.aside, vec![vec![0xff], b"{}".to_vec()]);
    assert_eq!(store.load(), Ok(None));
    store.text = Some(Vec::new());
    assert_eq!(store.load(), Ok(None));
    store.fail_load = true;
    assert!(store.load().is_err());
    store.fail_save = true;
    assert!(store.save("{}").is_err());
    store.fail_aside = true;
    assert!(store.set_aside().is_err());
    assert_eq!(store.writes, 2);
}

//! The browser keeps each game's achievements and high scores in its own `localStorage` entry (Q-8), sets an
//! unreadable record aside, and leaves every other entry alone.

use std::collections::BTreeMap;

use game::TickCtx;
use game::progress::{Achievement, ScoreTable};
use runtime::progress::{ProgressKeeper, ProgressStore};
use web::progress::{WebProgress, progress_key};
use web::settings::{CONTROLS_KEY, Storage};

static ACHIEVEMENTS: [Achievement; 1] = [Achievement::new("first-win", "First win", "Win.")];
static TABLES: [ScoreTable; 1] = [ScoreTable::new("points", "Points", 3)];

#[derive(Clone, Default)]
struct FakeStorage {
    entries: BTreeMap<String, String>,
    fail_writes: bool,
}

impl Storage for FakeStorage {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.entries.get(key).cloned())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if self.fail_writes {
            return Err("quota exceeded".into());
        }
        self.entries.insert(key.to_owned(), value.to_owned());
        Ok(())
    }
}

fn keeper(storage: FakeStorage) -> (ProgressKeeper<WebProgress<FakeStorage>>, Option<String>) {
    ProgressKeeper::for_run(
        WebProgress::new(storage, "pong"),
        &ACHIEVEMENTS,
        &TABLES,
        false,
    )
}

fn win() -> Vec<game::Event> {
    let mut ctx = TickCtx::new(1, 0);
    ctx.unlock(0);
    ctx.submit_score(0, 40);
    ctx.events().to_vec()
}

#[test]
fn each_game_keeps_its_record_in_its_own_entry() {
    assert_eq!(progress_key("pong"), "linterna.progress.pong");
    let mut storage = FakeStorage::default();
    storage
        .entries
        .insert(CONTROLS_KEY.into(), "{\"keep\":1}".into());
    let (mut first, warning) = keeper(storage);
    assert_eq!(warning, None);
    first.after_tick(&win()).unwrap();
    let entries = &first.store().storage().entries;
    assert_eq!(
        entries.keys().collect::<Vec<_>>(),
        [CONTROLS_KEY, "linterna.progress.pong"]
    );
    assert_eq!(entries[CONTROLS_KEY], "{\"keep\":1}");

    let (second, warning) = keeper(first.store().storage().clone());
    assert_eq!(warning, None);
    assert!(second.progress().is_unlocked("first-win"));
    assert_eq!(second.progress().scores("points")[0].score, 40);
    let other = WebProgress::new(first.store().storage().clone(), "lantern");
    assert_eq!(other.load(), Ok(None), "another game starts empty");
}

#[test]
fn an_unreadable_record_is_set_aside_and_a_failed_write_is_reported() {
    let mut storage = FakeStorage::default();
    storage
        .entries
        .insert("linterna.progress.pong".into(), "{oops".into());
    let (mut keeper, warning) = keeper(storage);
    assert!(warning.unwrap().contains("linterna.progress.pong"));
    assert!(keeper.progress().achievements.is_empty());
    let entries = &keeper.store().storage().entries;
    assert_eq!(entries["linterna.progress.pong.unreadable"], "{oops");
    assert_eq!(entries["linterna.progress.pong"], "");
    assert_eq!(
        keeper.store().load(),
        Ok(None),
        "an empty entry is no record"
    );
    keeper.after_tick(&win()).unwrap();
    assert!(
        keeper
            .store()
            .load()
            .unwrap()
            .unwrap()
            .is_unlocked("first-win")
    );

    let storage = FakeStorage {
        fail_writes: true,
        ..FakeStorage::default()
    };
    let (mut failing, _) = self::keeper(storage);
    let error = failing.after_tick(&win()).unwrap_err();
    assert!(error.contains("quota"), "{error}");
    assert!(
        failing.progress().is_unlocked("first-win"),
        "kept in memory"
    );
}

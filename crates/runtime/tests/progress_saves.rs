//! The progress record persists through the save slots (Q-8): it round-trips, a missing save starts empty, an
//! unreadable one is set aside and reported, and a replay never writes.

use game::progress::{Achievement, ScoreTable};
use game::{Event, TickCtx};
use runtime::progress::{MemoryProgress, PROGRESS_SLOT, ProgressKeeper, ProgressStore};
use runtime::saves::SaveSlots;
use std::path::PathBuf;

static ACHIEVEMENTS: [Achievement; 2] = [
    Achievement::new("first-win", "First win", "Win a match."),
    Achievement::new("hundred", "Hundred", "Defeat 100 zombies.").target(100),
];

static TABLES: [ScoreTable; 1] = [ScoreTable::new("points", "Points", 5)];

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("linterna-progress-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn slots(&self) -> SaveSlots {
        SaveSlots::in_dir(self.0.join("saves"))
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join("saves").join(format!("{name}.json"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn events(report: impl FnOnce(&mut TickCtx)) -> Vec<Event> {
    let mut ctx = TickCtx::new(1, 0);
    report(&mut ctx);
    ctx.events().to_vec()
}

fn keeper<S: ProgressStore>(store: S, replay: bool) -> (ProgressKeeper<S>, Option<String>) {
    ProgressKeeper::for_run(store, &ACHIEVEMENTS, &TABLES, replay)
}

#[test]
fn the_record_round_trips_through_the_save_slots() {
    let scratch = Scratch::new("round-trip");
    let (mut first, warning) = keeper(scratch.slots(), false);
    assert_eq!(warning, None, "a missing save is an empty record");
    assert_eq!(first.progress(), &Default::default());
    assert!(!scratch.file(PROGRESS_SLOT).exists());

    first
        .after_tick(&events(|ctx| ctx.emit("jump", 0, 1)))
        .unwrap();
    assert!(!scratch.file(PROGRESS_SLOT).exists(), "nothing changed");
    first
        .after_tick(&events(|ctx| {
            ctx.unlock(0);
            ctx.progress(1, 40);
            ctx.submit_score(0, 1200);
        }))
        .unwrap();
    first.after_tick(&events(|ctx| ctx.unlock(0))).unwrap();
    let unlocked: Vec<_> = first.take_unlocked().iter().map(|a| a.id).collect();
    assert_eq!(
        unlocked,
        ["first-win"],
        "newly unlocked since the last take"
    );
    assert!(first.take_unlocked().is_empty());
    assert!(scratch.file(PROGRESS_SLOT).is_file());

    let (second, warning) = keeper(scratch.slots(), false);
    assert_eq!(warning, None);
    assert_eq!(second.progress(), first.progress());
    assert!(second.progress().is_unlocked("first-win"));
    assert_eq!(second.progress().progress("hundred"), 40);
    assert_eq!(second.progress().scores("points")[0].score, 1200);
}

#[test]
fn an_unreadable_save_is_set_aside_and_play_starts_empty() {
    for (n, bad) in ["{", "[1, 2]", "{\"achievements\": 7}"]
        .into_iter()
        .enumerate()
    {
        let scratch = Scratch::new(&format!("corrupt-{n}"));
        std::fs::create_dir(scratch.0.join("saves")).unwrap();
        std::fs::write(scratch.file(PROGRESS_SLOT), bad).unwrap();

        let (mut keeper, warning) = keeper(scratch.slots(), false);
        let warning = warning.expect("an unreadable save is reported");
        assert!(warning.contains(PROGRESS_SLOT), "{warning}");
        assert_eq!(keeper.progress(), &Default::default());
        let aside = scratch.file(&format!("{PROGRESS_SLOT}-unreadable"));
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), bad);
        assert!(!scratch.file(PROGRESS_SLOT).exists());

        keeper.after_tick(&events(|ctx| ctx.unlock(0))).unwrap();
        let (again, warning) = self::keeper(scratch.slots(), false);
        assert_eq!(warning, None);
        assert!(again.progress().is_unlocked("first-win"));
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), bad, "kept");
    }
}

#[test]
fn memory_store_counts_writes_and_reports_bad_text() {
    let mut store = MemoryProgress::default();
    assert_eq!(store.load(), Ok(None));
    let (mut live, _) = keeper(store.clone(), false);
    live.after_tick(&events(|ctx| ctx.submit_score(0, 5)))
        .unwrap();
    live.after_tick(&events(|ctx| ctx.progress(1, 0))).unwrap();
    assert_eq!(live.store().writes, 1);

    store.text = Some("not json".into());
    let (bad, warning) = keeper(store, false);
    assert!(warning.is_some());
    assert_eq!(bad.store().aside.as_deref(), Some("not json"));
    assert_eq!(bad.store().text, None);
}

#[test]
fn a_replay_records_nothing_and_never_writes() {
    let scratch = Scratch::new("replay");
    let (mut replay, warning) = keeper(scratch.slots(), true);
    assert_eq!(warning, None);
    replay
        .after_tick(&events(|ctx| {
            ctx.unlock(0);
            ctx.submit_score(0, 99);
        }))
        .unwrap();
    assert!(replay.take_unlocked().is_empty());
    assert!(!replay.progress().is_unlocked("first-win"));
    assert!(!scratch.0.join("saves").exists(), "no folder, no file");

    let mut store = MemoryProgress {
        text: Some("{".into()),
        ..MemoryProgress::default()
    };
    let (mut replay, _) = keeper(store.clone(), true);
    replay.after_tick(&events(|ctx| ctx.unlock(1))).unwrap();
    assert_eq!(replay.store().writes, 0);
    assert_eq!(
        replay.store().aside,
        None,
        "a replay leaves even a bad save alone"
    );
    store.text = None;
    let (live, _) = keeper(store, false);
    assert_eq!(live.store().writes, 0, "opening writes nothing");
}

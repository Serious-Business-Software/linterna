//! The window's save hook and writer: saves made on the frame thread, written in order on another, loaded back
//! into a session that plays on; and a bug report refuses a game continued from a save.

use game::save::{MemoryStore, SaveError, SaveGame, SaveStore};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::game_saves::{SaveAction, SaveWriter, hook};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Count(u32);

struct Counter;

impl Game for Counter {
    type Config = ();
    type State = Count;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), seed: u32) -> Result<Count, ConfigError> {
        Ok(Count(seed))
    }

    fn tick(state: &mut Count, _inputs: &Inputs, ctx: &mut TickCtx) {
        state.0 = state.0.wrapping_mul(31).wrapping_add(ctx.rand(0, 0));
    }

    fn hash(state: &Count, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn draw(_state: &Count, _out: &mut DrawList) {}

    fn view(_state: &Count) -> View {
        View {
            center: game::WorldPos::default(),
            half_height: game::Fx::from_int(9),
        }
    }
}

impl SaveGame for Counter {
    const SLOTS: &'static [&'static str] = &["auto"];
    const QUICK_SAVE_KEYS: bool = false;
}

/// A store that refuses every write.
struct Full;

impl SaveStore for Full {
    fn read(&self, _slot: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn write(&mut self, _slot: &str, _text: &str) -> Result<(), String> {
        Err("disk full".into())
    }

    fn remove(&mut self, _slot: &str) -> Result<bool, String> {
        Ok(false)
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
}

fn played(ticks: u32) -> Session<Counter> {
    let mut s = Session::<Counter>::new((), 3, 60).unwrap();
    for _ in 0..ticks {
        s.step(&Inputs::default());
    }
    s
}

#[test]
fn saves_are_written_in_order_and_load_back() {
    let saves = hook::<Counter, _>(MemoryStore::default());
    assert_eq!(saves.slots(), ["auto"]);
    assert!(!saves.quick_keys());
    let mut writer = SaveWriter::new(saves.writer());
    for ticks in [10, 20, 30] {
        let (text, info) = saves.encode("quick", &played(ticks), 99).unwrap();
        writer.send(SaveAction::Save("quick"), text, info);
    }
    let done = writer.finished(true);
    let ticks: Vec<u32> = done.iter().map(|(_, r)| r.as_ref().unwrap().tick).collect();
    assert_eq!(ticks, [10, 20, 30]);
    assert!(writer.finished(true).is_empty());

    let (mut loaded, info) = saves.load("quick", 60).unwrap();
    assert_eq!((info.tick, info.saved_at_ms), (30, 99));
    let mut full = played(30);
    for _ in 0..40 {
        assert_eq!(
            loaded.step(&Inputs::default()),
            full.step(&Inputs::default())
        );
    }
    assert_eq!(
        saves.load("auto", 60).err(),
        Some(SaveError::NotFound("auto".into()))
    );
    assert_eq!(
        saves.encode("Bad Name", &played(1), 0).err(),
        Some(SaveError::BadSlotName)
    );
}

#[test]
fn a_refused_write_comes_back_as_its_error() {
    let saves = hook::<Counter, _>(Full);
    let mut writer = SaveWriter::new(saves.writer());
    let (text, info) = saves.encode("auto", &played(5), 0).unwrap();
    writer.send(SaveAction::Save("auto"), text, info);
    let done = writer.finished(true);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].1, Err(SaveError::Store("disk full".into())));
}

#[test]
fn a_bug_report_refuses_a_game_continued_from_a_save() {
    let root = std::env::temp_dir().join(format!("linterna-resumed-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let saved = played(12);
    let mut resumed =
        Session::<Counter>::resume(serde_json::json!(null), 3, 12, saved.state().clone(), 60)
            .unwrap();
    resumed.step(&Inputs::default());
    let err = runtime::bug_report::write(&resumed, &root, None).unwrap_err();
    assert!(
        format!("{err:#}").contains("continued from a save"),
        "{err:#}"
    );
    assert!(!root.exists());
    let folder = runtime::bug_report::write(&played(4), &root, None).unwrap();
    assert!(folder.join("replay.json").exists());
    std::fs::remove_dir_all(&root).unwrap();
}

//! Progress saves on the device: one file per slot, replaced all at once, with leftovers of an interrupted write
//! ignored.

use game::save::{SaveGame, SaveStore, Saves};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::saves::SaveFolder;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!("linterna-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Scratch(root)
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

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

impl SaveGame for Counter {}

#[test]
fn slots_are_files_that_read_back() {
    let scratch = Scratch::new("save-folder-files");
    let mut folder = SaveFolder::new(&scratch.0);
    assert_eq!(folder.slots(), Ok(Vec::new()));
    assert_eq!(folder.read("quick"), Ok(None));
    folder.write("quick", "one").unwrap();
    folder.write("quick", "two").unwrap();
    folder.write("slot-2", "three").unwrap();
    assert_eq!(folder.read("quick"), Ok(Some("two".into())));
    assert_eq!(scratch.files(), ["quick.json", "slot-2.json"]);
    assert_eq!(folder.remove("quick"), Ok(true));
    assert_eq!(folder.remove("quick"), Ok(false));
    assert_eq!(folder.slots(), Ok(vec!["slot-2".to_string()]));
}

#[test]
fn an_interrupted_write_leaves_the_previous_save() {
    let scratch = Scratch::new("save-folder-crash");
    let mut saves = Saves::<Counter, _>::new(SaveFolder::new(&scratch.0));
    let mut session = Session::<Counter>::new((), 4, 8).unwrap();
    for _ in 0..30 {
        session.step(&Inputs::default());
    }
    saves.save("quick", &session, 1).unwrap();
    // A crash before the rename leaves a half-written temporary file beside the slot.
    std::fs::write(scratch.0.join(".quick.999.0.tmp"), "{\"format\":\"linter").unwrap();
    std::fs::write(scratch.0.join("notes.txt"), "not a save").unwrap();
    let mut slots = saves.store().slots().unwrap();
    slots.sort();
    assert_eq!(slots, ["quick"]);
    let mut loaded = saves.load("quick", 8).unwrap();
    assert_eq!(loaded.hash(), session.hash());
    for _ in 0..20 {
        assert_eq!(
            loaded.step(&Inputs::default()),
            session.step(&Inputs::default())
        );
    }
    assert_eq!(saves.list().unwrap().len(), 1);
}

#[test]
fn a_failed_write_keeps_the_old_file_and_no_temporary() {
    let scratch = Scratch::new("save-folder-blocked");
    let mut folder = SaveFolder::new(&scratch.0);
    folder.write("open", "kept").unwrap();
    std::fs::create_dir_all(scratch.0.join("blocked.json").join("inner")).unwrap();
    assert!(folder.write("blocked", "new").is_err());
    assert_eq!(scratch.files(), ["blocked.json", "open.json"]);
    assert_eq!(folder.read("open"), Ok(Some("kept".into())));
}

#[test]
fn names_that_could_leave_the_folder_are_refused() {
    let scratch = Scratch::new("save-folder-names");
    let mut folder = SaveFolder::new(scratch.0.join("slots"));
    for bad in ["", "../x", "a/b", "a.b", "a\\b"] {
        assert!(folder.write(bad, "x").is_err(), "{bad:?}");
        assert!(folder.read(bad).is_err(), "{bad:?}");
        assert!(folder.remove(bad).is_err(), "{bad:?}");
    }
    assert!(!scratch.0.exists());
}

#[test]
fn on_device_saves_sit_in_the_data_folder() {
    let folder = SaveFolder::on_device("counter");
    let expected = runtime::platform::data_dir("counter").map(|d| d.join("saves").join("slots"));
    assert_eq!(folder.map(|f| f.dir().to_path_buf()), expected);
}

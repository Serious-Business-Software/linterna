//! MD-7a, conformance test 8: a save records its content and loads only with exactly that content (mods and runtime
//! content contract, rules 16 and 17).

use game::content::{ContentLibrary, ContentSet, Limits, Mismatch, Pack};
use game::save::{
    MemoryStore, SAVE_CONTENT_FORMAT_VERSION, SAVE_FORMAT_VERSION, SaveError, SaveFile, SaveGame,
    SaveStore, Saves,
};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use serde::{Deserialize, Serialize};

/// A game that adds `step.json` from its packs (or 1) and a random bit to a counter every tick.
struct Saver;

#[derive(Clone, Serialize, Deserialize)]
struct SaverState {
    value: i64,
}

impl Game for Saver {
    type Config = i64;
    type State = SaverState;
    const NAME: &'static str = "saver";
    const TICK_RATE: u32 = 60;

    fn init(config: &i64, _: u32) -> Result<SaverState, ConfigError> {
        Ok(SaverState { value: *config })
    }

    fn tick(state: &mut SaverState, _: &Inputs, ctx: &mut TickCtx) {
        let step = ctx.content().json::<i64>("step.json").ok().flatten();
        state.value += step.unwrap_or(1) + i64::from(ctx.rand(0, 0) & 1);
    }

    fn hash(state: &SaverState, h: &mut StateHasher) {
        h.write_u32(state.value as u32);
    }

    fn draw(_: &SaverState, _: &mut DrawList) {}

    fn view(_: &SaverState) -> View {
        View {
            center: WorldPos::default(),
            half_height: game::Fx::ONE,
        }
    }
}

impl SaveGame for Saver {}

fn pack(id: &str, step: &str) -> Pack {
    let json =
        format!(r#"{{"format":1,"id":"{id}","version":"1.0.0","game":"saver","title":"T"}}"#);
    let files = vec![("step.json".to_string(), step.as_bytes().to_vec())];
    Pack::from_files(id, json.as_bytes(), files, &Limits::DEFAULT).unwrap()
}

fn library(packs: &[Pack]) -> ContentLibrary {
    let mut library = ContentLibrary::new();
    for p in packs {
        library.add(p.clone());
    }
    library
}

/// A session with `packs` played 300 ticks, saved at tick 150, with the hashes of ticks 151 to 300.
fn saved(packs: Vec<Pack>) -> (Saves<Saver, MemoryStore>, Vec<fixed::StateHash>) {
    let set = ContentSet::new("saver", packs, &Limits::DEFAULT).unwrap();
    let mut s = Session::<Saver>::with_content(0, 3, None, set, 32).unwrap();
    let mut saves = Saves::<Saver, _>::new(MemoryStore::default());
    for _ in 0..150 {
        s.step(&Inputs::default());
    }
    saves.save("slot", &s, 7).unwrap();
    let later = (0..150).map(|_| s.step(&Inputs::default())).collect();
    (saves, later)
}

#[test]
fn a_save_with_content_is_format_3_and_plays_on_with_load_in() {
    let packs = vec![pack("base", "2"), pack("hard", "5")];
    let (saves, later) = saved(packs.clone());
    let text = saves.store().read("slot").unwrap().unwrap();
    let file = SaveFile::from_json(&text).unwrap();
    assert_eq!(file.format_version, SAVE_CONTENT_FORMAT_VERSION);
    assert_eq!(file.content.as_ref().unwrap().packs.len(), 2);
    let mut loaded = saves.load_in("slot", &library(&packs), 32).unwrap();
    assert_eq!(loaded.tick_index(), 150);
    for hash in later {
        assert_eq!(loaded.step(&Inputs::default()), hash);
    }
    // An unrelated pack in the library changes nothing.
    let mut more = packs.clone();
    more.push(pack("other", "9"));
    assert!(saves.load_in("slot", &library(&more), 32).is_ok());
}

#[test]
fn a_save_with_content_refuses_without_exactly_that_content() {
    let packs = vec![pack("base", "2"), pack("hard", "5")];
    let (saves, _) = saved(packs.clone());
    let err = saves.load("slot", 32).err().unwrap();
    assert!(matches!(&err, SaveError::Content(Mismatch::Missing { id, .. }) if id == "base"));
    assert!(
        err.to_string()
            .starts_with("the save needs content that is not loaded: pack base 1.0.0"),
        "{err}"
    );
    let changed = library(&[pack("base", "2"), pack("hard", "6")]);
    assert!(matches!(
        saves.load_in("slot", &changed, 32),
        Err(SaveError::Content(Mismatch::Changed { .. }))
    ));
    assert!(matches!(
        saves.load_in("slot", &library(&packs[1..]), 32),
        Err(SaveError::Content(Mismatch::Missing { .. }))
    ));
}

#[test]
fn a_save_without_content_is_unchanged() {
    let mut s = Session::<Saver>::new(0, 3, 32).unwrap();
    for _ in 0..20 {
        s.step(&Inputs::default());
    }
    let file = SaveFile::of(&s, 7).unwrap();
    assert_eq!(file.format_version, SAVE_FORMAT_VERSION);
    let text = file.to_json();
    assert!(!text.contains("\"content\""), "{text}");
    let back = SaveFile::from_json(&text).unwrap();
    let loaded: Session<Saver> = back.clone().into_session(32).unwrap();
    assert_eq!(loaded.hash(), s.hash());
    let loaded_in: Session<Saver> = back.into_session_in(&ContentLibrary::new(), 32).unwrap();
    assert_eq!(loaded_in.hash(), s.hash());
}

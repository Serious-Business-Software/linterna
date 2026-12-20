//! SV-15a: a launch context lists the game's filled save slots, so a title screen can offer "Continue". The list
//! reads from a save store by `SaveGame::SLOTS` index, leaves out saves that would not load, is recorded in the
//! replay, and is never kept inside a save.
use game::launch::{LaunchContext, SavedSlot};
use game::replay::verify;
use game::save::{MemoryStore, SaveError, SaveFile, SaveGame, SaveStore, Saves};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use serde::{Deserialize, Serialize};

/// A launch game whose state notes whether its `run` slot was filled at launch.
struct Suspend;

#[derive(Clone, Serialize, Deserialize)]
struct SuspendState {
    can_continue: bool,
    ticks: u32,
}

impl Game for Suspend {
    type Config = u32;
    type State = SuspendState;
    const NAME: &'static str = "suspend";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &u32, seed: u32) -> Result<SuspendState, ConfigError> {
        Suspend::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(_: &u32, _: u32, launch: &LaunchContext) -> Result<SuspendState, ConfigError> {
        Ok(SuspendState {
            can_continue: launch.saved(0).is_some(),
            ticks: 0,
        })
    }

    fn tick(state: &mut SuspendState, _: &Inputs, _: &mut TickCtx) {
        state.ticks += 1;
    }

    fn hash(state: &SuspendState, h: &mut StateHasher) {
        h.write_u32(u32::from(state.can_continue));
        h.write_u32(state.ticks);
    }

    fn draw(_: &SuspendState, _: &mut DrawList) {}

    fn view(_: &SuspendState) -> View {
        View {
            center: game::WorldPos::default(),
            half_height: game::Fx::ONE,
        }
    }

    fn adopt_profile(_: &mut SuspendState, _: game::launch::HostProfile<'_>) -> Result<(), String> {
        Ok(())
    }
}

impl SaveGame for Suspend {
    const STATE_VERSION: u32 = 2;
    const SLOTS: &'static [&'static str] = &["run", "spare", "newer", "broken"];

    fn label(state: &SuspendState) -> String {
        format!("tick {}", state.ticks)
    }
}

fn session_at(launch: LaunchContext, ticks: u32) -> Session<Suspend> {
    let mut session =
        Session::<Suspend>::from_json_launched(serde_json::json!(0), 3, Some(launch), 8).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session
}

/// A store that cannot list or read anything.
struct Broken;

impl SaveStore for Broken {
    fn read(&self, _: &str) -> Result<Option<String>, String> {
        Err("disk gone".into())
    }
    fn write(&mut self, _: &str, _: &str) -> Result<(), String> {
        Err("disk gone".into())
    }
    fn remove(&mut self, _: &str) -> Result<bool, String> {
        Err("disk gone".into())
    }
    fn slots(&self) -> Result<Vec<String>, String> {
        Err("disk gone".into())
    }
}

#[test]
fn filled_lists_loadable_saves_by_slot_index() {
    let mut saves = Saves::<Suspend, _>::new(MemoryStore::default());
    assert_eq!(saves.filled().unwrap(), Vec::new());
    let at_12 = session_at(LaunchContext::default(), 12);
    saves.save("spare", &at_12, 2_000).unwrap();
    saves
        .save("run", &session_at(LaunchContext::default(), 5), 1_000)
        .unwrap();
    // A save from a newer state version and a damaged one would not load, so neither is offered.
    let mut newer = SaveFile::of(&at_12, 3_000).unwrap();
    newer.state_version = 3;
    let store = saves.store_mut();
    store.write("newer", &newer.to_json()).unwrap();
    store
        .write("broken", "{\"format\":\"linterna-save\"}")
        .unwrap();
    // A slot outside SLOTS is not listed either.
    store
        .write("other", &SaveFile::of(&at_12, 4_000).unwrap().to_json())
        .unwrap();
    assert_eq!(
        saves.filled().unwrap(),
        vec![
            SavedSlot {
                slot: 0,
                tick: 5,
                saved_at_ms: 1_000,
                label: "tick 5".into(),
            },
            SavedSlot {
                slot: 1,
                tick: 12,
                saved_at_ms: 2_000,
                label: "tick 12".into(),
            },
        ]
    );
    let broken = Saves::<Suspend, _>::new(Broken);
    assert!(matches!(broken.filled(), Err(SaveError::Store(_))));
}

#[test]
fn the_list_reaches_init_and_the_replay_and_stays_out_of_saves() {
    let listed = vec![SavedSlot {
        slot: 0,
        tick: 40,
        saved_at_ms: 9,
        label: "tick 40".into(),
    }];
    let launch = LaunchContext {
        saves: listed.clone(),
        ..LaunchContext::default()
    };
    assert_eq!(launch.saved(0), Some(&listed[0]));
    assert_eq!(launch.saved(1), None);
    let session = session_at(launch.clone(), 10);
    assert!(session.state().can_continue);
    let record = session.record();
    assert_eq!(record.launch.as_ref().map(|l| &l.saves), Some(&listed));
    assert!(verify::<Suspend>(&record).is_ok());
    let text = serde_json::to_string(&record).unwrap();
    assert!(
        text.contains("\"saves\":[{\"slot\":0,\"tick\":40"),
        "{text}"
    );

    // The save keeps the launch context without the list, which would be stale once loaded.
    let file = SaveFile::of(&session, 0).unwrap();
    assert_eq!(file.launch.as_ref().map(|l| l.saves.len()), Some(0));
    let loaded = SaveFile::from_json(&file.to_json())
        .unwrap()
        .into_session::<Suspend>(8)
        .unwrap();
    assert_eq!(loaded.launch().map(|l| l.saves.len()), Some(0));
    assert!(loaded.state().can_continue);
}

#[test]
fn a_context_without_saves_reads_and_writes_as_before() {
    let old = r#"{"date":null,"capabilities":{"motion":false,"haptic_patterns":false,"microphone":"Absent"},"entry":2,"profile":null}"#;
    let context: LaunchContext = serde_json::from_str(old).unwrap();
    assert!(context.saves.is_empty());
    assert_eq!(serde_json::to_string(&context).unwrap(), old);
    let unknown = r#"{"saves":[{"slot":0,"tick":1,"saved_at_ms":2,"extra":3}]}"#;
    assert!(serde_json::from_str::<LaunchContext>(unknown).is_err());
}

//! The browser player acts on a game's save and load requests and on the quick-save keys with the desktop
//! window's rules, keeping the slots in `localStorage` entries: a save lands in its own entry, a load replaces the
//! session and plays on like the original, and every failure has a clear reason, never a guess.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use fixed::Fx;
use game::save::{SaveError, SaveGame};
use game::session::Session;
use game::{
    ConfigError, DrawList, Game, Inputs, PlayerInput, StateHasher, TickCtx, View, WorldPos,
};
use runtime::bindings::{Action, ActionMap, InputSource};
use runtime::game_saves::{QuickKey, SaveAction, hook, toast_lines};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use serde::{Deserialize, Serialize};
use web::saves::{PageSaves, WebSaves, save_key};
use web::settings::Storage;
use winit::keyboard::KeyCode;

const SAVE: u16 = 1;
const LOAD: u16 = 2;
const NO_SLOT: u16 = 4;

#[derive(Clone, Serialize, Deserialize)]
struct Steps(u32);

struct Walker;

impl Game for Walker {
    type Config = ();
    type State = Steps;
    const NAME: &'static str = "page-walker";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), seed: u32) -> Result<Steps, ConfigError> {
        Ok(Steps(seed))
    }

    fn tick(state: &mut Steps, inputs: &Inputs, ctx: &mut TickCtx) {
        state.0 = state
            .0
            .wrapping_mul(31)
            .wrapping_add(1 + ctx.rand(0, 0) % 4);
        let buttons = inputs.players[0].buttons;
        if buttons & SAVE != 0 {
            ctx.save_to(0);
        }
        if buttons & LOAD != 0 {
            ctx.load_from(0);
        }
        if buttons & NO_SLOT != 0 {
            ctx.save_to(7);
        }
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

impl SaveGame for Walker {
    const SLOTS: &'static [&'static str] = &["slot-1"];
}

/// Page storage the test can still read after the player's hook took a copy.
#[derive(Clone, Default)]
struct SharedPage(Arc<Mutex<BTreeMap<String, String>>>);

impl SharedPage {
    fn entry(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }

    fn put(&self, key: &str, value: &str) {
        self.0.lock().unwrap().insert(key.into(), value.into());
    }
}

impl Storage for SharedPage {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.entry(key))
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.put(key, value);
        Ok(())
    }

    fn remove(&mut self, key: &str) -> Result<bool, String> {
        Ok(self.0.lock().unwrap().remove(key).is_some())
    }

    fn keys(&self) -> Result<Vec<String>, String> {
        Ok(self.0.lock().unwrap().keys().cloned().collect())
    }
}

type Live = LiveSession<Walker, MemoryProfile, ScriptedClock>;

fn live() -> Live {
    let session = Session::<Walker>::new((), 5, 60).unwrap();
    Live::from_session(session, None, 60).unwrap()
}

fn page_saves(page: &SharedPage, bindings: &ActionMap) -> PageSaves<Walker> {
    let store = WebSaves::new(page.clone(), Walker::NAME);
    PageSaves::new(hook::<Walker, _>(store), bindings)
}

fn press(buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [0, 0],
        buttons,
    };
    inputs
}

/// Steps `live` once with `buttons` and acts on the tick's requests.
fn step(saves: &mut PageSaves<Walker>, live: &mut Live, buttons: u16) -> Vec<[String; 2]> {
    live.step(&press(buttons));
    let events = live.session().events().to_vec();
    saves
        .act(live, &events, None, 1_000)
        .iter()
        .map(|(action, outcome)| toast_lines(*action, outcome.as_ref()))
        .collect()
}

#[test]
fn a_tick_saves_to_its_slot_and_a_later_load_plays_on_like_the_original() {
    let page = SharedPage::default();
    let mut saves = page_saves(&page, &ActionMap::default());
    let mut live = live();
    for _ in 0..30 {
        step(&mut saves, &mut live, 0);
    }
    let toasts = step(&mut saves, &mut live, SAVE);
    assert_eq!(toasts, [["Saved".to_string(), "slot-1".to_string()]]);
    assert!(page.entry(&save_key(Walker::NAME, "slot-1")).is_some());
    let saved_tick = live.session().tick_index();
    let mut original: Vec<_> = Vec::new();
    for _ in 0..20 {
        original.push(live.step(&Inputs::default()));
    }

    let toasts = step(&mut saves, &mut live, LOAD);
    assert_eq!(toasts[0][0], "Loaded");
    assert_eq!(live.session().tick_index(), saved_tick);
    assert!(
        live.take_cycled(),
        "a load starts the loaded session as a new one"
    );
    let replayed: Vec<_> = (0..20).map(|_| live.step(&Inputs::default())).collect();
    assert_eq!(replayed, original);
}

#[test]
fn a_load_from_an_empty_or_damaged_slot_says_why_and_keeps_the_session() {
    let page = SharedPage::default();
    let mut saves = page_saves(&page, &ActionMap::default());
    let mut live = live();
    step(&mut saves, &mut live, 0);
    let toasts = step(&mut saves, &mut live, LOAD);
    assert_eq!(
        toasts,
        [["Not loaded".to_string(), "No save in slot-1".to_string()]]
    );
    assert_eq!(live.session().tick_index(), 2);

    page.put(&save_key(Walker::NAME, "slot-1"), "{\"not\": \"a save\"}");
    live.step(&press(LOAD));
    let events = live.session().events().to_vec();
    let outcomes = saves.act(&mut live, &events, None, 0);
    assert_eq!(outcomes.len(), 1);
    assert!(
        matches!(
            outcomes[0].1,
            Err(SaveError::NotASave | SaveError::Corrupt(_))
        ),
        "{:?}",
        outcomes[0].1
    );
    assert_eq!(live.session().tick_index(), 3);
}

#[test]
fn a_slot_index_past_the_slots_is_refused_by_name() {
    let page = SharedPage::default();
    let mut saves = page_saves(&page, &ActionMap::default());
    let mut live = live();
    live.step(&press(NO_SLOT));
    let events = live.session().events().to_vec();
    let outcomes = saves.act(&mut live, &events, None, 0);
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0].0, SaveAction::UnknownSlot(7));
    assert_eq!(outcomes[0].1, Err(SaveError::BadSlotName));
    assert_eq!(
        toast_lines(outcomes[0].0, outcomes[0].1.as_ref()),
        [
            "Not saved".to_string(),
            "The game has no save slot 7".to_string()
        ]
    );
}

#[test]
fn the_quick_keys_save_and_load_the_quick_slot_unless_the_game_binds_them() {
    let page = SharedPage::default();
    let mut saves = page_saves(&page, &ActionMap::default());
    assert!(saves.quick_keys());
    assert!(!saves.key(KeyCode::KeyA));
    assert!(saves.key(KeyCode::F5));
    let mut live = live();
    live.step(&Inputs::default());
    let quick = saves.take_quick();
    assert_eq!(quick, Some(QuickKey::Save));
    assert_eq!(saves.take_quick(), None);
    let outcomes = saves.act(&mut live, &[], quick, 0);
    assert_eq!(outcomes[0].0, SaveAction::Save("quick"));
    assert!(outcomes[0].1.is_ok());
    assert!(page.entry(&save_key(Walker::NAME, "quick")).is_some());

    live.step(&Inputs::default());
    assert!(saves.key(KeyCode::F8));
    let quick = saves.take_quick();
    let outcomes = saves.act(&mut live, &[], quick, 0);
    assert_eq!(outcomes[0].0, SaveAction::Load("quick"));
    assert!(outcomes[0].1.is_ok());
    assert_eq!(live.session().tick_index(), 1);

    let mut bound = ActionMap::default();
    bound
        .bind(0, Action::Start, InputSource::Key(KeyCode::F8))
        .unwrap();
    saves.rebind(&bound);
    assert!(!saves.quick_keys());
    assert!(!saves.key(KeyCode::F5));
    assert_eq!(saves.take_quick(), None);
}

#[test]
fn a_recording_never_loads_a_save() {
    let page = SharedPage::default();
    let mut saves = page_saves(&page, &ActionMap::default());
    let mut live = live();
    live.step(&Inputs::default());
    assert!(saves.key(KeyCode::F5));
    let quick = saves.take_quick();
    assert!(saves.act(&mut live, &[], quick, 0)[0].1.is_ok());

    let mut playback = Live::playback(Session::<Walker>::new((), 5, 60).unwrap());
    let outcomes = saves.act(&mut playback, &[], Some(QuickKey::Load), 0);
    assert_eq!(
        outcomes[0].1,
        Err(SaveError::Refused("a recording is playing".into()))
    );
    assert_eq!(playback.session().tick_index(), 0);
}

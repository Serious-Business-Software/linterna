//! SV-15c: a game empties a save slot from `tick` with `TickCtx::delete_save`, such as a suspended run's slot once
//! the run is continued or over. The browser player removes only that slot's entry, says nothing when it works
//! (an empty slot included), and the window's rules name the request and its failure.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use fixed::Fx;
use game::save::{DELETE, SaveError, SaveGame};
use game::session::Session;
use game::{ConfigError, DrawList, Event, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use runtime::bindings::ActionMap;
use runtime::game_saves::{SaveAction, hook, save_actions, toast_lines};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use serde::{Deserialize, Serialize};
use web::saves::{PageSaves, WebSaves, save_key};
use web::settings::Storage;

const SAVE_RUN: u16 = 1;
const DELETE_RUN: u16 = 2;

#[derive(Clone, Serialize, Deserialize)]
struct Ticks(u32);

struct Suspender;

impl Game for Suspender {
    type Config = ();
    type State = Ticks;
    const NAME: &'static str = "page-suspender";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<Ticks, ConfigError> {
        Ok(Ticks(0))
    }

    fn tick(state: &mut Ticks, inputs: &Inputs, ctx: &mut TickCtx) {
        state.0 += 1;
        let buttons = inputs.players[0].buttons;
        if buttons & SAVE_RUN != 0 {
            ctx.save_to(0);
        }
        if buttons & DELETE_RUN != 0 {
            ctx.delete_save(0);
        }
    }

    fn hash(state: &Ticks, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn draw(_state: &Ticks, _out: &mut DrawList) {}

    fn view(_state: &Ticks) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

impl SaveGame for Suspender {
    const SLOTS: &'static [&'static str] = &["run", "keep"];
}

/// Page storage the test can still read after the player's hook took a copy; `fail` makes removing refuse.
#[derive(Clone, Default)]
struct Page {
    entries: Arc<Mutex<BTreeMap<String, String>>>,
    fail: Arc<Mutex<bool>>,
}

impl Page {
    fn has(&self, key: &str) -> bool {
        self.entries.lock().unwrap().contains_key(key)
    }
}

impl Storage for Page {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.entries.lock().unwrap().get(key).cloned())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.entries
            .lock()
            .unwrap()
            .insert(key.into(), value.into());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> Result<bool, String> {
        if *self.fail.lock().unwrap() {
            return Err("storage is read-only".into());
        }
        Ok(self.entries.lock().unwrap().remove(key).is_some())
    }

    fn keys(&self) -> Result<Vec<String>, String> {
        Ok(self.entries.lock().unwrap().keys().cloned().collect())
    }
}

type Live = LiveSession<Suspender, MemoryProfile, ScriptedClock>;

fn step(saves: &mut PageSaves<Suspender>, live: &mut Live, buttons: u16) -> Vec<[String; 2]> {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons;
    live.step(&inputs);
    let events = live.session().events().to_vec();
    saves
        .act(live, &events, None, 1_000)
        .iter()
        .map(|(action, outcome)| toast_lines(*action, outcome.as_ref()))
        .collect()
}

#[test]
fn a_delete_request_empties_only_its_slot_without_a_toast() {
    let page = Page::default();
    let store = WebSaves::new(page.clone(), Suspender::NAME);
    let mut saves = PageSaves::new(hook::<Suspender, _>(store), &ActionMap::default());
    let session = Session::<Suspender>::new((), 1, 60).unwrap();
    let mut live = Live::from_session(session, None, 60).unwrap();
    let run = save_key(Suspender::NAME, "run");
    let keep = save_key(Suspender::NAME, "keep");
    page.entries
        .lock()
        .unwrap()
        .insert(keep.clone(), "other".into());

    assert_eq!(step(&mut saves, &mut live, SAVE_RUN).len(), 1);
    assert!(page.has(&run));
    assert_eq!(
        step(&mut saves, &mut live, DELETE_RUN),
        Vec::<[String; 2]>::new()
    );
    assert!(!page.has(&run));
    assert!(page.has(&keep));
    // Deleting an empty slot is no news either.
    assert_eq!(
        step(&mut saves, &mut live, DELETE_RUN),
        Vec::<[String; 2]>::new()
    );

    // A failure is shown, by name.
    step(&mut saves, &mut live, SAVE_RUN);
    *page.fail.lock().unwrap() = true;
    assert_eq!(
        step(&mut saves, &mut live, DELETE_RUN),
        [[
            "Not deleted".to_string(),
            "The device refused the save".to_string()
        ]]
    );
    assert!(page.has(&run));
}

#[test]
fn delete_requests_are_named_like_saves_and_loads() {
    let event = |id| Event {
        kind: DELETE,
        id,
        value: 0,
    };
    let slots: &'static [&'static str] = &["run"];
    assert_eq!(
        save_actions(&[event(0), event(3)], slots, None),
        [SaveAction::Delete("run"), SaveAction::UnknownSlot(3)]
    );
    assert_eq!(
        toast_lines(
            SaveAction::Delete("run"),
            Err(&SaveError::Store("x".into()))
        ),
        [
            "Not deleted".to_string(),
            "The device refused the save".to_string()
        ]
    );
}

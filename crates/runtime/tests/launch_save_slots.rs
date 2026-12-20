//! SV-15b: a live host lists the game's filled save slots in each new session's launch context, read from the same
//! store its saves go to, so a title screen knows whether to offer "Continue" and a replay of the session starts
//! the same way.
use game::launch::{Capabilities, LaunchContext, SavedSlot};
use game::replay::verify;
use game::save::{SaveGame, SaveStore};
use game::{
    ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos, buttons,
};
use runtime::game_saves::{hook, list_saves_at_launch};
use runtime::launch::{LaunchDriver, LiveSession, MemoryProfile, ScriptedClock, SeedPolicy};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// ACTION ends the session (back to the title, a fresh session). The state notes whether `run` was filled at launch.
#[derive(Clone, Serialize, Deserialize)]
struct TitleState {
    can_continue: bool,
    ticks: u32,
}

struct Title;

impl Game for Title {
    type Config = u32;
    type State = TitleState;
    const NAME: &'static str = "title";
    const TICK_RATE: u32 = 10;
    const LAUNCH_CONTEXT: bool = true;
    fn init(c: &u32, s: u32) -> Result<TitleState, ConfigError> {
        Title::init_launched(c, s, &LaunchContext::default())
    }
    fn init_launched(_: &u32, _: u32, l: &LaunchContext) -> Result<TitleState, ConfigError> {
        Ok(TitleState {
            can_continue: l.saved(0).is_some(),
            ticks: 0,
        })
    }
    fn tick(state: &mut TitleState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.ticks += 1;
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            ctx.end_session(0);
        }
    }
    fn hash(state: &TitleState, h: &mut StateHasher) {
        h.write_u32(u32::from(state.can_continue));
        h.write_u32(state.ticks);
    }
    fn draw(_: &TitleState, _: &mut DrawList) {}
    fn view(_: &TitleState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn adopt_profile(_: &mut TitleState, _: game::launch::HostProfile<'_>) -> Result<(), String> {
        Ok(())
    }
}

impl SaveGame for Title {
    const SLOTS: &'static [&'static str] = &["run", "spare"];
    fn label(state: &TitleState) -> String {
        format!("tick {}", state.ticks)
    }
}

fn driver() -> LaunchDriver<MemoryProfile, ScriptedClock> {
    let clock = ScriptedClock {
        today: None,
        wall: 10_000,
        next_entropy: 100,
    };
    let (driver, _) = LaunchDriver::live::<Title>(
        Some(MemoryProfile::default()),
        clock,
        Capabilities::none(),
        SeedPolicy::Fixed(3),
    );
    driver
}

fn press() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons::ACTION;
    inputs
}

#[test]
fn each_new_session_lists_the_slots_filled_when_it_starts() {
    let saves = hook::<Title, _>(game::save::MemoryStore::default());
    let mut driver = driver();
    list_saves_at_launch(Some(&mut driver), Some(saves.as_ref()));
    let mut live = LiveSession::<Title, _, _>::live(json!(1), 3, Some(driver), 10).unwrap();
    assert_eq!(live.session().launch().map(|l| l.saves.len()), Some(0));
    assert!(!live.session().state().can_continue);

    // The game saves to `run` at tick 4; the running session's context does not change.
    for _ in 0..4 {
        live.step(&Inputs::default());
    }
    let (text, info) = saves.encode("run", live.session(), 777).unwrap();
    (saves.writer())(&info.slot, &text).unwrap();
    assert_eq!(live.session().launch().map(|l| l.saves.len()), Some(0));

    // Back to the title: the new session's context lists the save, and its replay verifies with it.
    live.step(&press());
    live.step(&Inputs::default());
    assert!(live.take_cycled());
    let expected = vec![SavedSlot {
        slot: 0,
        tick: 4,
        saved_at_ms: 777,
        label: "tick 4".into(),
    }];
    assert_eq!(live.session().launch().map(|l| &l.saves), Some(&expected));
    assert!(live.session().state().can_continue);
    assert!(verify::<Title>(&live.session().record()).is_ok());
    assert!(live.take_warnings().is_empty());
}

#[test]
fn an_unreadable_store_lists_nothing_and_says_why() {
    let mut driver = driver();
    driver.set_saves(Box::new(|| Err("disk gone".into())));
    let mut live = LiveSession::<Title, _, _>::live(json!(1), 3, Some(driver), 10).unwrap();
    assert_eq!(live.session().launch().map(|l| l.saves.len()), Some(0));
    let warnings = live.take_warnings();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("save slots not read (disk gone)")),
        "{warnings:?}"
    );
}

#[test]
fn without_a_hook_or_a_driver_nothing_is_listed() {
    let mut driver = driver();
    list_saves_at_launch::<Title, _, _>(Some(&mut driver), None);
    let live = LiveSession::<Title, _, _>::live(json!(1), 3, Some(driver), 10).unwrap();
    assert_eq!(live.session().launch().map(|l| l.saves.len()), Some(0));
    let mut store = game::save::MemoryStore::default();
    store.write("run", "x").unwrap();
    let saves = hook::<Title, _>(store);
    list_saves_at_launch::<Title, MemoryProfile, ScriptedClock>(None, Some(saves.as_ref()));
}

//! Rollback netcode conformance tests 4 and 4a: `Game::NETPLAY` defaults to `OFF`, `Shell<G>` keeps it `OFF`,
//! and `prepare_inputs` clamps and checks UI candidates in slot order identically for local and online sessions.

use fixed::{Fx, WorldPos};
use game::session::{Session, prepare_inputs};
use game::widget::{Anchor, Place, Rejection};
use game::{
    ConfigError, DrawList, Game, Inputs, MouseInput, NetInputs, Netplay, Shell, StateHasher,
    TickCtx, UiAction, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct MenuConfig {
    bots: u8,
    rounds: u8,
}

#[derive(Clone, Default, Serialize)]
struct MenuState {
    seen_ui: Vec<Option<UiAction>>,
    seen_player: Vec<usize>,
}

const ROOT: WidgetId = WidgetId::of("menu.root", 0);
const OFF_BTN: WidgetId = WidgetId::of("menu.off", 0);
const ON_BTN: WidgetId = WidgetId::of("menu.on", 0);
const TOGGLE: WidgetId = WidgetId::of("menu.toggle", 0);
const MISSING: WidgetId = WidgetId::of("menu.missing", 0);

struct DefaultGame;

impl Game for DefaultGame {
    type Config = MenuConfig;
    type State = MenuState;
    const NAME: &'static str = "default-game";
    const TICK_RATE: u32 = 60;
    fn init(_config: &MenuConfig, _seed: u32) -> Result<MenuState, ConfigError> {
        Ok(MenuState::default())
    }
    fn tick(state: &mut MenuState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.seen_ui.push(inputs.ui);
        state.seen_player.push(inputs.ui_player());
    }
    fn hash(state: &MenuState, h: &mut StateHasher) {
        h.write_u32(state.seen_ui.len() as u32);
    }
    fn draw(_state: &MenuState, _out: &mut DrawList) {}
    fn view(_state: &MenuState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(_state: &MenuState, ui: &mut UiTree) {
        ui.screen(ROOT, Place::screen(Anchor::Center), |n| {
            n.button(OFF_BTN, "Disabled").enabled(false);
            n.button(ON_BTN, "Enabled");
            n.toggle(TOGGLE, "Toggle", false);
        });
    }
}

struct OnlineGame;

impl Game for OnlineGame {
    type Config = MenuConfig;
    type State = MenuState;
    const NAME: &'static str = "online-game";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(2, 4).drop_in(true);

    fn online_config(config: MenuConfig) -> MenuConfig {
        MenuConfig { bots: 0, ..config }
    }

    fn init(config: &MenuConfig, seed: u32) -> Result<MenuState, ConfigError> {
        DefaultGame::init(config, seed)
    }
    fn tick(state: &mut MenuState, inputs: &Inputs, ctx: &mut TickCtx) {
        DefaultGame::tick(state, inputs, ctx);
    }
    fn hash(state: &MenuState, h: &mut StateHasher) {
        DefaultGame::hash(state, h);
    }
    fn draw(state: &MenuState, out: &mut DrawList) {
        DefaultGame::draw(state, out);
    }
    fn view(state: &MenuState) -> View {
        DefaultGame::view(state)
    }
    fn ui(state: &MenuState, ui: &mut UiTree) {
        DefaultGame::ui(state, ui);
    }
}

#[test]
fn netplay_declaration_defaults_off() {
    assert_eq!(DefaultGame::NETPLAY, Netplay::OFF);
    assert!(!DefaultGame::NETPLAY.is_on());
    let cfg = MenuConfig { bots: 1, rounds: 3 };
    assert_eq!(DefaultGame::online_config(cfg), cfg);
    assert_eq!(
        OnlineGame::online_config(cfg),
        MenuConfig { bots: 0, rounds: 3 }
    );

    assert_eq!(fields(Netplay::OFF), (0, 0, false, false));
    assert!(OnlineGame::NETPLAY.is_on());
    assert_eq!(fields(OnlineGame::NETPLAY), (2, 4, true, true));

    let no_spec = Netplay::players(1, 2).spectators(false);
    assert!(no_spec.is_on());
    assert_eq!(fields(no_spec), (1, 2, false, false));

    assert_eq!(Shell::<OnlineGame>::NETPLAY, Netplay::OFF);
    assert!(!Shell::<OnlineGame>::NETPLAY.is_on());
}

#[test]
#[should_panic(expected = "min >= 1")]
fn netplay_players_panics_when_min_is_zero() {
    let _ = Netplay::players(0, 2);
}

#[test]
#[should_panic(expected = "max <= 4")]
fn netplay_players_panics_when_max_exceeds_four() {
    let _ = Netplay::players(1, 5);
}

#[test]
#[should_panic(expected = "min <= max")]
fn netplay_players_panics_when_min_exceeds_max() {
    let _ = Netplay::players(3, 2);
}

#[test]
fn prepare_inputs_checks_candidates_in_slot_order() {
    let state = MenuState::default();
    let unbased = MouseInput {
        pos: WorldPos {
            chunk: [0, 0],
            local: [Fx::from_int(1025), Fx::from_int(-1)],
        },
        buttons: 1,
        wheel: 0,
    };
    let mut raw = Inputs {
        mouse: Some(unbased),
        ui: Some(UiAction::Back),
        net: Some(NetInputs {
            present: 0b1111_0111,
            ui_player: 3,
            pointers: [Some(unbased), None, None, None],
        }),
        ..Inputs::default()
    };
    raw.players[0].axis = [5, -9];

    // Slot 0 is disabled, slot 2 is valid: slot 2 wins, inputs.ui (Back) is ignored, first rejection kept.
    let (prepared, rejection) = prepare_inputs::<DefaultGame>(
        &state,
        &raw,
        &[
            (0, UiAction::Activate(OFF_BTN)),
            (2, UiAction::Activate(ON_BTN)),
        ],
    );
    assert_eq!(prepared.ui, Some(UiAction::Activate(ON_BTN)));
    assert_eq!(prepared.ui_player(), 2);
    assert_eq!(prepared.net.unwrap().ui_player, 2);
    assert_eq!(prepared.net.unwrap().present, 0b0111);
    assert_eq!(prepared.players[0].axis, [1, -1]);
    assert_eq!(prepared.mouse, Some(unbased.clamped()));
    assert_eq!(prepared.pointer(0), Some(unbased.clamped()));
    assert_eq!(rejection, Some(Rejection::Disabled));
    assert_eq!(prepared.clamped(), prepared);

    // Passing candidate is canonicalized (toggle value 7 becomes 1).
    let (canon, rej) = prepare_inputs::<DefaultGame>(
        &state,
        &raw,
        &[
            (1, UiAction::Set(TOGGLE, 7)),
            (2, UiAction::Activate(ON_BTN)),
        ],
    );
    assert_eq!(canon.ui, Some(UiAction::Set(TOGGLE, 1)));
    assert_eq!(canon.ui_player(), 1);
    assert_eq!(rej, None);
    assert_eq!(canon.clamped(), canon);

    // With no valid candidate, ui is None and ui_player is 0.
    let (none_valid, rej) = prepare_inputs::<DefaultGame>(
        &state,
        &raw,
        &[
            (0, UiAction::Activate(OFF_BTN)),
            (1, UiAction::Activate(MISSING)),
        ],
    );
    assert_eq!(none_valid.ui, None);
    assert_eq!(none_valid.ui_player(), 0);
    assert_eq!(none_valid.net.unwrap().ui_player, 0);
    assert_eq!(rej, Some(Rejection::Disabled));
    assert_eq!(none_valid.clamped(), none_valid);

    // With empty candidates, inputs.ui itself is ignored.
    let (empty_cand, rej) = prepare_inputs::<DefaultGame>(&state, &raw, &[]);
    assert_eq!(empty_cand.ui, None);
    assert_eq!(empty_cand.ui_player(), 0);
    assert_eq!(rej, None);
    assert_eq!(empty_cand.clamped(), empty_cand);

    // Local session behavior matches Session::step before this change.
    let mut local = Session::<DefaultGame>::new(MenuConfig { bots: 0, rounds: 1 }, 1, 4).unwrap();
    let local_raw = Inputs {
        ui: Some(UiAction::Set(TOGGLE, 5)),
        ..Inputs::default()
    };
    local.step(&local_raw);
    assert_eq!(local.ui_rejection(), None);
    assert_eq!(local.record().inputs[0].ui, Some(UiAction::Set(TOGGLE, 1)));
    assert_eq!(local.record().inputs[0].net, None);
    assert_eq!(local.state().seen_ui[0], Some(UiAction::Set(TOGGLE, 1)));
    assert_eq!(local.state().seen_player[0], 0);

    let local_bad = Inputs {
        ui: Some(UiAction::Activate(OFF_BTN)),
        ..Inputs::default()
    };
    local.step(&local_bad);
    assert_eq!(local.ui_rejection(), Some(Rejection::Disabled));
    assert_eq!(local.record().inputs[1].ui, None);
    assert_eq!(local.record().inputs[1].net, None);

    // A recorded online tick re-checked through Session::step gives the same ui and ui_player.
    let mut online = Session::<DefaultGame>::new(MenuConfig { bots: 0, rounds: 1 }, 1, 4).unwrap();
    online.step(&prepared);
    assert_eq!(online.ui_rejection(), None);
    assert_eq!(online.record().inputs[0], prepared);
    assert_eq!(
        online.record().inputs[0].ui,
        Some(UiAction::Activate(ON_BTN))
    );
    assert_eq!(online.record().inputs[0].ui_player(), 2);
    assert_eq!(online.state().seen_player[0], 2);

    // Passing a candidate whose slot is out of range (>= 4) clamps net.ui_player to 0.
    let (bad_slot, rej) =
        prepare_inputs::<DefaultGame>(&state, &raw, &[(5, UiAction::Activate(ON_BTN))]);
    assert_eq!(bad_slot.ui, Some(UiAction::Activate(ON_BTN)));
    assert_eq!(bad_slot.ui_player(), 0);
    assert_eq!(bad_slot.net.unwrap().ui_player, 0);
    assert_eq!(rej, None);
    assert_eq!(bad_slot.clamped(), bad_slot);

    // Raw out-of-range ui_player is clamped to 0 before Session::step passes the candidate.
    let out_of_range = Inputs {
        ui: Some(UiAction::Activate(ON_BTN)),
        net: Some(NetInputs {
            present: 0b0011,
            ui_player: 7,
            pointers: [None; 4],
        }),
        ..Inputs::default()
    };
    online.step(&out_of_range);
    assert_eq!(online.ui_rejection(), None);
    assert_eq!(
        online.record().inputs[1].ui,
        Some(UiAction::Activate(ON_BTN))
    );
    assert_eq!(online.record().inputs[1].ui_player(), 0);
    assert_eq!(
        online.record().inputs[1].clamped(),
        online.record().inputs[1]
    );

    // Rejected online UI action in Session::step clears both ui and net.ui_player.
    let rejected_online = Inputs {
        ui: Some(UiAction::Activate(OFF_BTN)),
        net: Some(NetInputs {
            present: 0b0101,
            ui_player: 2,
            pointers: [None; 4],
        }),
        ..Inputs::default()
    };
    online.step(&rejected_online);
    assert_eq!(online.ui_rejection(), Some(Rejection::Disabled));
    assert_eq!(online.record().inputs[2].ui, None);
    assert_eq!(online.record().inputs[2].ui_player(), 0);
    assert_eq!(online.record().inputs[2].net.unwrap().ui_player, 0);
    assert_eq!(
        online.record().inputs[2].clamped(),
        online.record().inputs[2]
    );
}

fn fields(n: Netplay) -> (u8, u8, bool, bool) {
    (
        n.min_players(),
        n.max_players(),
        n.allows_drop_in(),
        n.allows_spectators(),
    )
}

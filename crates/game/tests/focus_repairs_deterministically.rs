//! UI conformance test 6: focus and the held slot are repaired before each action when widgets vanish, are disabled,
//! or a modal opens and closes (Fixed rule 6), into the first of the focus order (Fixed rule 7).

use fixed::{Fx, WorldPos};
use game::session::Session;
use game::widget::{Anchor, Place, SlotContent, ui_tick};
use game::{
    Atlas, ConfigError, DrawList, Game, Inputs, SpriteId, StateHasher, TickCtx, UiAction, UiState,
    UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct Config {
    capture: bool,
}

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[],
};

fn button(i: u32) -> WidgetId {
    WidgetId::of("button", i)
}

const SLOT: WidgetId = WidgetId::of("slot", 0);
const YES: WidgetId = WidgetId::of("yes", 0);
const NO: WidgetId = WidgetId::of("no", 0);

#[derive(Clone, Serialize)]
struct State {
    ui: UiState,
    capture: bool,
    buttons: u32,
    disabled: Option<u32>,
    modal: bool,
    slot: Option<bool>,
}

/// Commands that change the state after the UI has run, carried in player one's buttons.
const REMOVE: u16 = 1;
const DISABLE_0: u16 = 2;
const MODAL: u16 = 4;
const EMPTY_SLOT: u16 = 8;
const DROP_SLOT: u16 = 16;

struct Repair;

impl Game for Repair {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "repair";
    const TICK_RATE: u32 = 60;
    fn init(config: &Config, _seed: u32) -> Result<State, ConfigError> {
        Ok(State {
            ui: UiState::default(),
            capture: config.capture,
            buttons: 4,
            disabled: None,
            modal: false,
            slot: Some(true),
        })
    }
    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        ui_tick::<Repair>(state, inputs, ctx, |s| &mut s.ui);
        let bits = inputs.players[0].buttons;
        if bits & REMOVE != 0 {
            state.buttons -= 1;
        }
        if bits & DISABLE_0 != 0 {
            state.disabled = Some(0);
        }
        if bits & MODAL != 0 {
            state.modal = !state.modal;
        }
        if bits & EMPTY_SLOT != 0 {
            state.slot = Some(false);
        }
        if bits & DROP_SLOT != 0 {
            state.slot = None;
        }
    }
    fn hash(state: &State, h: &mut StateHasher) {
        state.ui.hash_into(h);
        h.write_u32(state.buttons);
    }
    fn draw(_state: &State, _out: &mut DrawList) {}
    fn view(_state: &State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(state: &State, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(
            WidgetId::of("main", 0),
            Place::screen(Anchor::Center),
            |n| {
                for i in 0..state.buttons {
                    let mut d = n.button(button(i), "b");
                    d.enabled(state.disabled != Some(i));
                    if i == 2 {
                        d.order(0);
                    }
                }
                if let Some(full) = state.slot {
                    let item = full.then_some(SlotContent {
                        sprite: SpriteId::new(&ATLAS, 0),
                        frame: 0,
                        count: 1,
                        tags: 1,
                    });
                    n.slot(SLOT, item, 1);
                }
            },
        );
        if state.modal {
            ui.modal(
                WidgetId::of("dialog", 0),
                Place::screen(Anchor::Center),
                |n| {
                    n.button(YES, "Yes");
                    n.button(NO, "No").order(1);
                },
            );
        }
        ui.capture_navigation(state.capture);
    }
}

fn run(capture: bool, steps: &[(Option<UiAction>, u16)]) -> Session<Repair> {
    let mut s = Session::<Repair>::new(Config { capture }, 1, 4).unwrap();
    for &(ui, buttons) in steps {
        let mut inputs = Inputs {
            ui,
            ..Inputs::default()
        };
        inputs.players[0].buttons = buttons;
        s.step(&inputs);
    }
    s
}

fn focus(s: &Session<Repair>) -> Option<WidgetId> {
    s.state().ui.focus()
}

#[test]
fn capturing_trees_focus_the_first_of_the_order_when_nothing_is_focused() {
    let s = run(true, &[(None, 0)]);
    assert_eq!(
        focus(&s),
        Some(button(2)),
        "order 0 comes before unset orders"
    );
    let s = run(false, &[(None, 0)]);
    assert_eq!(
        focus(&s),
        None,
        "a HUD that does not capture keeps no focus"
    );
}

#[test]
fn a_vanished_focus_moves_to_the_first_of_the_order_or_clears() {
    let focus_3 = Some(UiAction::Focus(button(3)));
    let s = run(true, &[(focus_3, REMOVE)]);
    assert_eq!(
        focus(&s),
        Some(button(3)),
        "repair happens before the next action, not after the tick"
    );
    let s = run(true, &[(focus_3, REMOVE), (None, 0)]);
    assert_eq!(focus(&s), Some(button(2)));
    let s = run(false, &[(focus_3, REMOVE), (None, 0)]);
    assert_eq!(focus(&s), None);
    let s = run(
        false,
        &[(Some(UiAction::Focus(button(0))), DISABLE_0), (None, 0)],
    );
    assert_eq!(focus(&s), None, "a disabled widget is not focusable");
    let s = run(
        true,
        &[(Some(UiAction::Focus(button(0))), DISABLE_0), (None, 0)],
    );
    assert_eq!(focus(&s), Some(button(2)));
}

#[test]
fn a_modal_traps_focus_and_releases_it_when_it_closes() {
    let opened = [(Some(UiAction::Focus(button(1))), MODAL), (None, 0)];
    let s = run(false, &opened);
    assert_eq!(focus(&s), Some(NO), "the first of the modal's order");
    let mut closed = opened.to_vec();
    closed.extend([(Some(UiAction::Focus(YES)), MODAL), (None, 0)]);
    assert_eq!(focus(&run(false, &closed)), None);
    assert_eq!(focus(&run(true, &closed)), Some(button(2)));
}

#[test]
fn the_held_slot_is_cleared_when_it_empties_or_vanishes() {
    let pick = Some(UiAction::Activate(SLOT));
    let s = run(false, &[(pick, 0), (None, 0)]);
    assert_eq!(s.state().ui.held(), Some(SLOT));
    let s = run(false, &[(pick, EMPTY_SLOT), (None, 0)]);
    assert_eq!(s.state().ui.held(), None);
    let s = run(false, &[(pick, DROP_SLOT), (None, 0)]);
    assert_eq!(s.state().ui.held(), None);
}

#[test]
fn repairs_are_part_of_the_hash_and_replay_exactly() {
    let steps = [
        (Some(UiAction::Focus(button(3))), REMOVE),
        (None, MODAL),
        (None, 0),
        (None, MODAL),
        (None, 0),
    ];
    let a = run(true, &steps);
    let b = run(true, &steps);
    assert_eq!(a.record(), b.record());
    assert_eq!(game::replay::verify::<Repair>(&a.record()).unwrap(), None);
    let unrepaired = run(true, &[(Some(UiAction::Focus(button(3))), REMOVE)]);
    let repaired = run(
        true,
        &[(Some(UiAction::Focus(button(3))), REMOVE), (None, 0)],
    );
    let mut h = StateHasher::new();
    unrepaired.state().ui.hash_into(&mut h);
    let mut g = StateHasher::new();
    repaired.state().ui.hash_into(&mut g);
    assert_ne!(h.finish(), g.finish());
}

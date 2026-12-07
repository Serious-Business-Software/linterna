//! UI conformance test 4: `Session::step` checks each UI action against the tree of the pre-tick state, records
//! the checked form, and keeps the reason for a dropped one.

use fixed::{Fx, WorldPos};
use game::replay::verify;
use game::session::Session;
use game::widget::{Anchor, Place, Rejection, SliderRange, SlotContent};
use game::{
    Atlas, ConfigError, DrawList, Game, Inputs, Shell, ShellPhase, SpriteId, StateHasher, TickCtx,
    UiAction, UiState, UiText, UiTree, View, WidgetId, buttons,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct PickerConfig {}

#[derive(Clone, Default, Serialize)]
struct PickerState {
    ui: UiState,
    modal: bool,
    seen: Vec<Option<UiAction>>,
}

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[],
};

fn id(key: &str) -> WidgetId {
    WidgetId::of(key, 0)
}

struct Picker;

impl Game for Picker {
    type Config = PickerConfig;
    type State = PickerState;
    const NAME: &'static str = "picker";
    const TICK_RATE: u32 = 60;
    fn init(_config: &PickerConfig, _seed: u32) -> Result<PickerState, ConfigError> {
        Ok(PickerState::default())
    }
    fn tick(state: &mut PickerState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.seen.push(inputs.ui);
        match inputs.ui {
            Some(UiAction::Activate(w)) if w == id("open") => state.modal = true,
            Some(UiAction::Activate(w)) if w == id("close") => state.modal = false,
            _ => {}
        }
    }
    fn hash(state: &PickerState, h: &mut StateHasher) {
        h.write_u32(u32::from(state.modal));
        for seen in &state.seen {
            h.write_u32(serde_json::to_string(seen).unwrap().len() as u32);
        }
    }
    fn draw(_state: &PickerState, _out: &mut DrawList) {}
    fn view(_state: &PickerState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(state: &PickerState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(id("main"), Place::screen(Anchor::Center), |n| {
            n.button(id("open"), "Open");
            n.button(id("off"), "Off").enabled(false);
            n.toggle(id("toggle"), "Toggle", false);
            let range = SliderRange {
                min: Fx::ZERO,
                max: Fx::ONE,
                step: Fx(16384),
            };
            n.slider(id("slider"), "Slider", Fx::ZERO, range);
            n.tabs(id("tabs"), &["a".into(), "b".into()], 0);
            let item = SlotContent {
                sprite: SpriteId::new(&ATLAS, 0),
                frame: 0,
                count: 1,
                tags: 1,
            };
            n.slot(id("full"), Some(item), 1);
            n.slot(id("empty"), None, 1);
            n.slot(id("picky"), None, 2);
            n.text_field(id("name"), "", 8);
        });
        if state.modal {
            ui.modal(id("dialog"), Place::screen(Anchor::Center), |n| {
                n.button(id("close"), "Close");
            });
        }
    }
}

fn session() -> Session<Picker> {
    Session::new(PickerConfig {}, 3, 4).unwrap()
}

fn with(action: UiAction) -> Inputs {
    Inputs {
        ui: Some(action),
        ..Inputs::default()
    }
}

fn chunk(s: &str) -> UiText {
    UiText::new(s).unwrap()
}

#[test]
fn each_rejection_is_dropped_before_the_tick_and_reported() {
    let mv = |from: &str, to: &str| UiAction::Move {
        from: id(from),
        to: id(to),
    };
    let cases = [
        (UiAction::Activate(id("missing")), Rejection::Unknown),
        (UiAction::Activate(id("off")), Rejection::Disabled),
        (UiAction::Activate(id("slider")), Rejection::WrongRole),
        (UiAction::Alternate(id("open")), Rejection::WrongRole),
        (UiAction::Set(id("open"), 1), Rejection::WrongRole),
        (mv("full", "full"), Rejection::SameSlot),
        (mv("empty", "full"), Rejection::Empty),
        (mv("full", "picky"), Rejection::NotAccepted),
        (
            UiAction::Text {
                field: id("toggle"),
                chunk: chunk("x"),
                last: true,
            },
            Rejection::WrongRole,
        ),
    ];
    let mut s = session();
    for (tick, (action, rejection)) in cases.into_iter().enumerate() {
        s.step(&with(action));
        assert_eq!(s.ui_rejection(), Some(rejection), "{action:?}");
        assert_eq!(
            s.record().inputs[tick].ui,
            None,
            "the dropped form is recorded"
        );
        assert_eq!(s.state().seen[tick], None, "the tick never saw it");
        s.step(&Inputs::default());
        assert_eq!(
            s.ui_rejection(),
            None,
            "each step reports only its own action"
        );
    }
    assert_eq!(verify::<Picker>(&s.record()).unwrap(), None);
}

#[test]
fn accepted_actions_are_recorded_in_their_canonical_form() {
    let mut s = session();
    let cases = [
        (
            UiAction::Set(id("slider"), 8192),
            UiAction::Set(id("slider"), 16384),
        ),
        (
            UiAction::Set(id("slider"), 1 << 20),
            UiAction::Set(id("slider"), 65536),
        ),
        (
            UiAction::Set(id("toggle"), 5),
            UiAction::Set(id("toggle"), 1),
        ),
        (UiAction::Set(id("tabs"), 7), UiAction::Set(id("tabs"), 1)),
        (
            UiAction::Move {
                from: id("full"),
                to: id("empty"),
            },
            UiAction::Move {
                from: id("full"),
                to: id("empty"),
            },
        ),
        (UiAction::Back, UiAction::Back),
        (UiAction::Focus(id("name")), UiAction::Focus(id("name"))),
    ];
    for (tick, (sent, recorded)) in cases.into_iter().enumerate() {
        s.step(&with(sent));
        assert_eq!(s.ui_rejection(), None, "{sent:?}");
        assert_eq!(s.record().inputs[tick].ui, Some(recorded));
        assert_eq!(s.state().seen[tick], Some(recorded));
    }
    let replay = s.record();
    assert_eq!(verify::<Picker>(&replay).unwrap(), None);
    let json = serde_json::to_string(&replay.inputs[0]).unwrap();
    assert!(
        json.ends_with(r#""ui":{"set":[1717169084,16384]}}"#),
        "{json}"
    );
}

#[test]
fn the_check_uses_the_state_before_the_tick() {
    let mut s = session();
    s.step(&with(UiAction::Activate(id("open"))));
    assert_eq!(s.ui_rejection(), None);
    assert!(s.state().modal);
    s.step(&with(UiAction::Activate(id("open"))));
    assert_eq!(s.ui_rejection(), Some(Rejection::OutOfScope));
    s.step(&with(UiAction::Activate(id("close"))));
    assert_eq!(s.ui_rejection(), None);
    assert!(!s.state().modal);
    s.step(&with(UiAction::Activate(id("close"))));
    assert_eq!(s.ui_rejection(), Some(Rejection::Unknown));
    let recorded: Vec<_> = s.record().inputs.iter().map(|i| i.ui).collect();
    assert_eq!(
        recorded,
        [
            Some(UiAction::Activate(id("open"))),
            None,
            Some(UiAction::Activate(id("close"))),
            None
        ]
    );
    let end = s.hash();
    s.seek(1).unwrap();
    assert!(s.state().modal);
    s.seek(4).unwrap();
    assert_eq!(s.hash(), end);
}

#[test]
fn games_without_a_tree_reject_every_action() {
    struct Plain;
    impl Game for Plain {
        type Config = PickerConfig;
        type State = u32;
        const NAME: &'static str = "plain";
        const TICK_RATE: u32 = 60;
        fn init(_config: &PickerConfig, _seed: u32) -> Result<u32, ConfigError> {
            Ok(0)
        }
        fn tick(state: &mut u32, inputs: &Inputs, _ctx: &mut TickCtx) {
            *state += u32::from(inputs.ui.is_some());
        }
        fn hash(state: &u32, h: &mut StateHasher) {
            h.write_u32(*state);
        }
        fn draw(_state: &u32, _out: &mut DrawList) {}
        fn view(_state: &u32) -> View {
            View {
                center: WorldPos::default(),
                half_height: Fx::ONE,
            }
        }
    }
    let mut s = Session::<Plain>::new(PickerConfig {}, 1, 1).unwrap();
    for action in [UiAction::Back, UiAction::Activate(id("open"))] {
        s.step(&with(action));
        assert_eq!(s.ui_rejection(), Some(Rejection::NoTree));
    }
    assert_eq!(*s.state(), 0);
    assert!(s.record().inputs.iter().all(|i| i.ui.is_none()));
}

#[test]
fn the_shell_forwards_the_tree_only_while_the_game_plays() {
    let mut s = Session::<Shell<Picker>>::new(PickerConfig {}, 2, 4).unwrap();
    assert!(UiTree::of::<Shell<Picker>>(s.state()).is_empty());
    s.step(&with(UiAction::Back));
    assert_eq!(s.ui_rejection(), Some(Rejection::NoTree));
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    s.step(&start);
    assert_eq!(s.state().phase(), ShellPhase::Playing);
    assert_eq!(
        UiTree::of::<Shell<Picker>>(s.state()),
        UiTree::of::<Picker>(s.state().inner())
    );
    s.step(&with(UiAction::Activate(id("open"))));
    assert_eq!(s.ui_rejection(), None);
    assert!(s.state().inner().modal);
}

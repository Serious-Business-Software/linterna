//! `Game::ui` declares a structural tree from the state: roles, ids, parents, values and labels in tree order.

use fixed::{Fx, WorldPos};
use game::widget::{Anchor, Axis, Place, Role, SliderRange, SlotContent, Span, TextRef, t};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiState, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

#[derive(Clone, Serialize)]
struct MenuState {
    ui: UiState,
    sound: bool,
    open: bool,
}

const MENU: WidgetId = WidgetId::of("menu", 0);
const PLAY: WidgetId = WidgetId::of("menu.play", 0);
const SOUND: WidgetId = WidgetId::of("menu.sound", 0);
const VOLUME: WidgetId = WidgetId::of("menu.volume", 0);
const TABS: WidgetId = WidgetId::of("menu.tabs", 0);
const LIST: WidgetId = WidgetId::of("menu.list", 0);
const NAME: WidgetId = WidgetId::of("menu.name", 0);
const CONFIRM: WidgetId = WidgetId::of("confirm", 0);

fn slot(i: u32) -> WidgetId {
    WidgetId::of("bag.slot", i)
}

struct Menu;

impl Game for Menu {
    type Config = NoConfig;
    type State = MenuState;
    const NAME: &'static str = "menu";
    const TICK_RATE: u32 = 60;

    fn init(_config: &NoConfig, _seed: u32) -> Result<MenuState, ConfigError> {
        Ok(MenuState {
            ui: UiState::default(),
            sound: true,
            open: false,
        })
    }
    fn tick(_state: &mut MenuState, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &MenuState, _h: &mut StateHasher) {}
    fn draw(_state: &MenuState, _out: &mut DrawList) {}
    fn view(_state: &MenuState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(5),
        }
    }
    fn ui(state: &MenuState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(MENU, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.label(t("menu.title"));
                n.button(PLAY, t("menu.play")).order(2);
                n.toggle(SOUND, "Sound", state.sound).selected(true);
                let range = SliderRange {
                    min: Fx::ZERO,
                    max: Fx::ONE,
                    step: Fx(6553),
                };
                n.slider(VOLUME, t("menu.volume"), Fx(32768), range);
                n.tabs(TABS, &[t("tab.a"), t("tab.b")], 1);
                n.progress(Fx::from_int(3));
                n.list(LIST, |n| {
                    n.row(|n| {
                        n.spacer();
                    });
                });
                n.grid(3, |n| {
                    let item = SlotContent {
                        sprite: sprite(),
                        frame: 2,
                        count: 5,
                        tags: 1,
                    };
                    n.slot(slot(0), Some(item), 1);
                    n.slot(slot(1), None, 3);
                });
                n.text_field(NAME, "Ada", 16);
                n.scroll(WidgetId::of("menu.scroll", 0), Axis::Horizontal, |n| {
                    n.rich(vec![Span::Text {
                        text: "hi".into(),
                        color: Some("gold"),
                    }]);
                    n.stack(|_| {});
                });
            });
        });
        if state.open {
            ui.modal(CONFIRM, Place::safe(Anchor::Center), |n| {
                n.button(WidgetId::of("confirm.yes", 0), t("confirm.yes"))
                    .enabled(false);
            });
            ui.capture_navigation(true);
        }
    }
}

static ATLAS: game::Atlas = game::Atlas {
    pages: &[],
    rects: &[],
    sprites: &[],
};

fn sprite() -> game::SpriteId {
    game::SpriteId::new(&ATLAS, 0)
}

fn tree(open: bool) -> UiTree {
    let mut state = Menu::init(&NoConfig {}, 1).unwrap();
    state.open = open;
    UiTree::of::<Menu>(&state)
}

#[test]
fn widgets_come_in_tree_order_with_their_parents() {
    let tree = tree(false);
    let roles: Vec<(Role, Option<usize>)> =
        tree.widgets().iter().map(|w| (w.role, w.parent)).collect();
    use Role::*;
    assert_eq!(
        roles,
        [
            (Screen, None),
            (Column, Some(0)),
            (Label, Some(1)),
            (Button, Some(1)),
            (Toggle, Some(1)),
            (Slider, Some(1)),
            (Tabs, Some(1)),
            (Progress, Some(1)),
            (List, Some(1)),
            (Row, Some(8)),
            (Spacer, Some(9)),
            (Grid, Some(1)),
            (Slot, Some(11)),
            (Slot, Some(11)),
            (TextField, Some(1)),
            (Scroll, Some(1)),
            (Rich, Some(15)),
            (Stack, Some(15)),
        ]
    );
    assert!(!tree.is_empty() && !tree.captures_navigation());
    assert_eq!(tree.index(PLAY), Some(3));
    assert_eq!(tree.widgets()[0].place, Some(Place::screen(Anchor::Center)));
}

#[test]
fn widgets_keep_their_ids_values_and_labels() {
    let tree = tree(false);
    let play = tree.get(PLAY).unwrap();
    assert_eq!(
        (play.id, play.key, play.order),
        (Some(PLAY), "menu.play", Some(2))
    );
    let sound = tree.get(SOUND).unwrap();
    assert_eq!((sound.value, sound.selected, sound.key), (1, true, ""));
    assert_eq!(sound.label, Some(TextRef::Raw("Sound".into())));
    let volume = tree.get(VOLUME).unwrap();
    assert_eq!(
        (volume.value, volume.range.unwrap().step),
        (32768, Fx(6553))
    );
    let tabs = tree.get(TABS).unwrap();
    assert_eq!((tabs.tabs, tabs.value, tabs.spans.len()), (2, 1, 2));
    assert_eq!(tree.widgets()[7].value, 65536, "progress clamps to 1");
    assert_eq!(tree.get(LIST).unwrap().axis, Axis::Vertical);
    assert_eq!(tree.widgets()[11].columns, 3);
    let filled = tree.get(slot(0)).unwrap();
    assert_eq!((filled.slot.unwrap().count, filled.accepts), (5, 1));
    assert_eq!(tree.get(slot(1)).unwrap().slot, None);
    let name = tree.get(NAME).unwrap();
    assert_eq!((name.text.as_deref(), name.max_bytes), (Some("Ada"), 16));
    assert_eq!(tree.widgets()[0].key, "");
    assert!(tree.get(WidgetId::of("missing", 0)).is_none());
}

#[test]
fn a_modal_is_a_second_root() {
    let tree = tree(true);
    let modal = tree.index(CONFIRM).unwrap();
    assert_eq!(tree.widgets()[modal].role, Role::Modal);
    assert_eq!(tree.widgets()[modal].parent, None);
    let yes = tree.get(WidgetId::of("confirm.yes", 0)).unwrap();
    assert_eq!((yes.parent, yes.enabled), (Some(modal), false));
    assert!(tree.captures_navigation());
}

#[test]
fn a_game_without_ui_declares_nothing() {
    struct Plain;
    impl Game for Plain {
        type Config = NoConfig;
        type State = u8;
        const NAME: &'static str = "plain";
        const TICK_RATE: u32 = 60;
        fn init(_config: &NoConfig, _seed: u32) -> Result<u8, ConfigError> {
            Ok(0)
        }
        fn tick(_state: &mut u8, _inputs: &Inputs, _ctx: &mut TickCtx) {}
        fn hash(_state: &u8, _h: &mut StateHasher) {}
        fn draw(_state: &u8, _out: &mut DrawList) {}
        fn view(_state: &u8) -> View {
            View {
                center: WorldPos::default(),
                half_height: Fx::ONE,
            }
        }
    }
    let tree = UiTree::of::<Plain>(&0);
    assert!(tree.is_empty() && tree.widgets().is_empty());
    assert_eq!(tree, UiTree::default());
}

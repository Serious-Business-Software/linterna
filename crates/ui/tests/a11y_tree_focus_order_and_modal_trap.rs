use fixed::Fx;
use game::a11y::{Politeness, SoundSide};
use game::widget::{Anchor, Place, UiState, UiTree};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WidgetId, WorldPos};
use serde::{Deserialize, Serialize};
use ui::a11y::{A11yId, A11yTree, LiveEntry};
use ui::{Strings, Theme, UiEnv, UiView, layout};

const BG: WidgetId = WidgetId::of("bg", 0);
const B1: WidgetId = WidgetId::of("b1", 0);
const B2: WidgetId = WidgetId::of("b2", 0);
const B_DIS: WidgetId = WidgetId::of("b_dis", 0);
const TABS: WidgetId = WidgetId::of("tabs", 0);
const MODAL: WidgetId = WidgetId::of("modal", 0);
const M1: WidgetId = WidgetId::of("m1", 0);

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct DummyConfig;

#[derive(Clone, Debug, Default, Serialize)]
struct State {
    ui: UiState,
    modal: bool,
    modal_disabled: bool,
}

struct TestGame;

impl Game for TestGame {
    type Config = DummyConfig;
    type State = State;
    const NAME: &'static str = "a11y_modal";
    const TICK_RATE: u32 = 30;
    fn init(_: &DummyConfig, _: u32) -> Result<State, ConfigError> {
        Ok(State::default())
    }
    fn tick(_: &mut State, _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &State, _: &mut StateHasher) {}
    fn draw(_: &State, _: &mut DrawList) {}
    fn view(_: &State) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(4),
        }
    }
    fn ui(state: &State, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(BG, Place::screen(Anchor::TopLeft), |n| {
            n.button(B1, "First").order(2);
            n.button(B2, "Second").order(1);
            n.button(B_DIS, "Off").enabled(false);
            n.tabs(TABS, &["X".into(), "Y".into()], 0).order(3);
        });
        if state.modal {
            ui.modal(MODAL, Place::screen(Anchor::Center), |n| {
                n.column(|n| {
                    n.label("Confirm?").class("heading");
                    n.button(M1, "OK").enabled(!state.modal_disabled);
                })
                .enabled(!state.modal_disabled);
            });
        }
    }
}

#[test]
fn focus_order_modal_trap_live_nesting_and_disabled_fallback() {
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let view = UiView::new();
    let live = [LiveEntry {
        id: A11yId::announcement(7),
        event: "door".into(),
        text: "Door opened".into(),
        side: Some(SoundSide::Right),
        politeness: Politeness::Polite,
        remaining_ms: 3000,
    }];

    // No modal: focus_order follows order overrides and expands Tabs to Tab children; disabled stays visible.
    let s0 = State::default();
    let t0 = UiTree::of::<TestGame>(&s0);
    let (l0, _) = layout(&t0, &Theme::default(), &env, &strings, &view, None);
    let a0 = A11yTree::build(&t0, &l0, &env, &strings, &view, None, &live);
    assert_eq!(
        a0.focus_order(),
        &[
            A11yId::widget(B2),
            A11yId::widget(B1),
            A11yId::tab(TABS, 0),
            A11yId::tab(TABS, 1),
        ]
    );
    let dis = a0.node(A11yId::widget(B_DIS)).unwrap();
    assert!(dis.state.disabled && dis.actions.is_empty());
    assert!(
        a0.node(A11yId::ROOT)
            .unwrap()
            .children
            .contains(&live[0].id)
    );

    // Modal open: background omitted from root, live nested inside modal, modal named from heading.
    let s1 = State {
        modal: true,
        ..State::default()
    };
    let t1 = UiTree::of::<TestGame>(&s1);
    let (l1, _) = layout(&t1, &Theme::default(), &env, &strings, &view, None);
    let a1 = A11yTree::build(&t1, &l1, &env, &strings, &view, None, &live);
    let root1 = a1.node(A11yId::ROOT).unwrap();
    assert_eq!(root1.children, vec![A11yId::widget(MODAL)]);
    let mnode = a1.node(A11yId::widget(MODAL)).unwrap();
    assert_eq!(mnode.name, "Confirm?");
    assert!(mnode.state.modal);
    assert!(mnode.children.contains(&live[0].id));
    assert_eq!(a1.focus, A11yId::widget(M1));

    // Disabled modal: focus falls back safely to the modal node itself (always present in tree).
    let s2 = State {
        modal: true,
        modal_disabled: true,
        ..State::default()
    };
    let t2 = UiTree::of::<TestGame>(&s2);
    let (l2, _) = layout(&t2, &Theme::default(), &env, &strings, &view, None);
    let a2 = A11yTree::build(&t2, &l2, &env, &strings, &view, None, &[]);
    assert!(a2.focus_order().is_empty());
    assert_eq!(a2.focus, A11yId::widget(MODAL));
    assert!(a2.node(a2.focus).is_some());
}

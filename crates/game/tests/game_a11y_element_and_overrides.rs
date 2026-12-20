use fixed::Fx;
use game::a11y::A11yRole;
use game::widget::{Anchor, Place, Rejection, Role, UiEvent, UiState, UiTree, ui_tick};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiAction, UiText, View, WidgetId,
    WorldPos,
};
use serde::{Deserialize, Serialize};

const SCREEN: WidgetId = WidgetId::of("s", 0);
const BTN: WidgetId = WidgetId::of("btn", 0);
const ELEM: WidgetId = WidgetId::of("elem", 0);
const ELEM_ALT: WidgetId = WidgetId::of("elem.alt", 0);
const FIELD: WidgetId = WidgetId::of("field", 0);

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct DummyConfig;

#[derive(Clone, Debug, Default, Serialize)]
struct State {
    ui: UiState,
    with_elem: bool,
    with_overrides: bool,
}

struct TestGame;

impl Game for TestGame {
    type Config = DummyConfig;
    type State = State;
    const NAME: &'static str = "a11y_elem";
    const TICK_RATE: u32 = 30;
    fn init(_: &DummyConfig, _: u32) -> Result<State, ConfigError> {
        Ok(State::default())
    }
    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        let _ = ui_tick::<TestGame>(state, inputs, ctx, |s| &mut s.ui);
    }
    fn hash(state: &State, h: &mut StateHasher) {
        state.ui.hash_into(h);
    }
    fn draw(_: &State, _: &mut DrawList) {}
    fn view(_: &State) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(4),
        }
    }
    fn ui(state: &State, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(SCREEN, Place::screen(Anchor::TopLeft), |n| {
            let mut btn = n.button(BTN, "Play");
            if state.with_overrides {
                btn.a11y_name("Start game")
                    .a11y_value("ready")
                    .a11y_description("Begins a new match")
                    .a11y_role(A11yRole::Status)
                    .expanded(true)
                    .a11y_hidden(false);
            }
            n.text_field(FIELD, "hi", 40);
            if state.with_elem {
                n.element(ELEM, "Tile 1")
                    .place(Place::world(
                        WorldPos::from_units(Fx::from_int(2), Fx::from_int(1)),
                        Anchor::Center,
                    ))
                    .a11y_name("Grass tile")
                    .a11y_role(A11yRole::GridCell);
                n.element(ELEM_ALT, "Card")
                    .alternate()
                    .expanded(false)
                    .a11y_hidden(true);
            }
        });
    }
}

#[test]
fn element_role_checks_actions_and_round_trips_a11y_fields() {
    let mut state = State {
        with_elem: true,
        with_overrides: true,
        ..State::default()
    };
    let tree = UiTree::of::<TestGame>(&state);
    let elem = tree.get(ELEM).unwrap();
    assert_eq!(elem.role, Role::Element);
    assert_eq!(elem.role.name(), "element");
    assert_eq!(elem.a11y_role, Some(A11yRole::GridCell));
    assert!(elem.place.is_some());
    assert!(tree.get(ELEM_ALT).unwrap().a11y_hidden);
    assert_eq!(tree.get(ELEM_ALT).unwrap().expanded, Some(false));

    assert!(tree.focus_order().contains(&ELEM));
    assert_eq!(tree.check(UiAction::Focus(ELEM)), Ok(UiAction::Focus(ELEM)));
    assert_eq!(
        tree.check(UiAction::Activate(ELEM)),
        Ok(UiAction::Activate(ELEM))
    );
    assert_eq!(
        tree.check(UiAction::Alternate(ELEM)),
        Err(Rejection::WrongRole)
    );
    assert_eq!(
        tree.check(UiAction::Alternate(ELEM_ALT)),
        Ok(UiAction::Alternate(ELEM_ALT))
    );
    assert_eq!(
        tree.check(UiAction::Set(ELEM, 1)),
        Err(Rejection::WrongRole)
    );
    assert_eq!(
        tree.check(UiAction::Move {
            from: ELEM,
            to: ELEM
        }),
        Err(Rejection::SameSlot)
    );
    assert_eq!(
        tree.check(UiAction::Move {
            from: ELEM,
            to: ELEM_ALT
        }),
        Err(Rejection::WrongRole)
    );
    assert_eq!(
        tree.check(UiAction::Text {
            field: ELEM,
            chunk: UiText::new("a").unwrap(),
            last: true
        }),
        Err(Rejection::WrongRole)
    );

    let mut ctx = TickCtx::new(1, 0);
    let ev = state
        .ui
        .apply(&tree, Some(UiAction::Activate(ELEM)), &mut ctx);
    assert_eq!(ev, Some(UiEvent::Activated(ELEM)));
    assert_eq!(state.ui.focus(), Some(ELEM));
    let ev2 = state
        .ui
        .apply(&tree, Some(UiAction::Alternate(ELEM_ALT)), &mut ctx);
    assert_eq!(ev2, Some(UiEvent::Alternate(ELEM_ALT)));
    assert!(tree.describe().contains("element"));
}

#[test]
fn overrides_do_not_change_describe_and_has_pending_text_tracks_chunks() {
    let base = State::default();
    let overridden = State {
        with_overrides: true,
        ..State::default()
    };
    assert_eq!(
        UiTree::of::<TestGame>(&base).describe(),
        UiTree::of::<TestGame>(&overridden).describe()
    );
    let mut state = State::default();
    let tree = UiTree::of::<TestGame>(&state);
    assert!(!tree.has_pending_text(FIELD));
    let mut ctx = TickCtx::new(1, 0);
    state.ui.apply(
        &tree,
        Some(UiAction::Text {
            field: FIELD,
            chunk: UiText::new("ab").unwrap(),
            last: false,
        }),
        &mut ctx,
    );
    let tree2 = UiTree::of::<TestGame>(&state);
    assert!(tree2.has_pending_text(FIELD));
    assert!(!tree2.has_pending_text(BTN));
}

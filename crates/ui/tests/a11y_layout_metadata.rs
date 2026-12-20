use fixed::Fx;
use game::widget::{Anchor, Place, Size, UiState, UiTree, t};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WidgetId, WorldPos};
use serde::{Deserialize, Serialize};
use ui::{Strings, Theme, UiEnv, UiView, layout};

const SCREEN: WidgetId = WidgetId::of("s", 0);
const TABS: WidgetId = WidgetId::of("tabs", 0);
const ELEM: WidgetId = WidgetId::of("elem", 0);

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct DummyConfig;

#[derive(Clone, Debug, Default, Serialize)]
struct State {
    ui: UiState,
    world_root: bool,
}

struct TestGame;

impl Game for TestGame {
    type Config = DummyConfig;
    type State = State;
    const NAME: &'static str = "a11y_layout_meta";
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
        let place = if state.world_root {
            Place::world(WorldPos::from_units(Fx::ZERO, Fx::ZERO), Anchor::Center)
        } else {
            Place::screen(Anchor::TopLeft)
        };
        ui.screen(SCREEN, place, |n| {
            n.tabs(TABS, &["One".into(), "Two".into(), "Three".into()], 1);
            n.element(ELEM, t("elem.tile"))
                .width(Size::Px(40))
                .height(Size::Px(40));
        });
    }
}

#[test]
fn layout_stores_per_tab_rects_and_unprojected_flags() {
    let state = State::default();
    let tree = UiTree::of::<TestGame>(&state);
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let (laid, _) = layout(
        &tree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        None,
    );
    let tabs = laid.tab_rects(TABS).expect("tab rects stored");
    assert_eq!(tabs.len(), 3);
    assert!(tabs[0].w.raw() > 0 && tabs[0].h.raw() > 0);
    assert!(tabs[1].x.raw() >= tabs[0].x.raw() + tabs[0].w.raw());
    assert!(tabs[2].x.raw() >= tabs[1].x.raw() + tabs[1].w.raw());
    assert!(!laid.is_unprojected(0));

    let world = State {
        world_root: true,
        ..State::default()
    };
    let wtree = UiTree::of::<TestGame>(&world);
    let (no_cam, _) = layout(
        &wtree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        None,
    );
    assert!(no_cam.is_unprojected(0));
    let (with_cam, _) = layout(
        &wtree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        Some(&TestGame::view(&world)),
    );
    assert!(!with_cam.is_unprojected(0));
}

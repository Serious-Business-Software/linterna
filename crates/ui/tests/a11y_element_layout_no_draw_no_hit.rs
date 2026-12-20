use fixed::{Fx, Vec2Fx};
use game::widget::{Anchor, Axis, Justify, Place, Size, UiState, UiTree};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiAction, View, WidgetId, WorldPos,
};
use serde::{Deserialize, Serialize};
use ui::a11y::{A11yId, A11yTree};
use ui::{Strings, Theme, UiEnv, UiView, describe_ui, draw, layout};

const SCR: WidgetId = WidgetId::of("scr", 0);
const SCR_ONLY: WidgetId = WidgetId::of("scr_only", 0);
const SCROLL: WidgetId = WidgetId::of("scroll", 0);
const B1: WidgetId = WidgetId::of("b1", 0);
const B2: WidgetId = WidgetId::of("b2", 0);
const ELEM_WORLD: WidgetId = WidgetId::of("elem_w", 0);
const ELEM_FOC: WidgetId = WidgetId::of("elem_f", 0);

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct DummyConfig;

#[derive(Clone, Debug, Default, Serialize)]
struct State {
    ui: UiState,
    only_elem: bool,
}

struct TestGame;

impl Game for TestGame {
    type Config = DummyConfig;
    type State = State;
    const NAME: &'static str = "a11y_elem_layout";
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
        if state.only_elem {
            ui.screen(SCR_ONLY, Place::screen(Anchor::TopLeft), |n| {
                n.element(ELEM_FOC, "Card Ace")
                    .place(Place::screen(Anchor::TopLeft).offset(100, 100))
                    .width(Size::Px(80))
                    .height(Size::Px(120));
            });
            return;
        }
        ui.screen(SCR, Place::screen(Anchor::TopLeft), |n| {
            n.row(|n| {
                n.button(B1, "One");
                // Decl::place on a non-Element must be ignored.
                n.button(B2, "Two")
                    .place(Place::screen(Anchor::BottomRight));
                n.element(ELEM_WORLD, "Map Tile")
                    .place(Place::world(
                        WorldPos::from_units(Fx::from_int(2), Fx::ZERO),
                        Anchor::Center,
                    ))
                    .width(Size::Px(90))
                    .height(Size::Px(90));
            })
            .width(Size::Px(400))
            .gap(10)
            .justify(Justify::SpaceBetween);
            n.scroll(SCROLL, Axis::Vertical, |n| {
                n.label("Row 0").height(Size::Px(40));
                n.element(ELEM_FOC, "Floating pin")
                    .place(Place::screen(Anchor::Center))
                    .width(Size::Px(40))
                    .height(Size::Px(40));
            })
            .height(Size::Px(60));
        });
    }
}

#[test]
fn placed_element_projects_skips_flow_clip_draw_and_hit() {
    let mut state = State::default();
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let view = UiView::new();
    let cam = TestGame::view(&state);
    let tree = UiTree::of::<TestGame>(&state);

    let (laid, _) = layout(&tree, &Theme::default(), &env, &strings, &view, Some(&cam));
    let ew = laid.rect(ELEM_WORLD).unwrap().to_px();
    // World x = +2 with half_height = 4 -> 640 + 2 * 90 = 820 center, 90x90 -> [775, 315, 90, 90].
    assert_eq!(ew, [775, 315, 90, 90]);
    // Placed element inside scroll must not be clipped and must not overflow scroll content (40 <= 60).
    let ef_idx = tree.index(ELEM_FOC).unwrap();
    assert_eq!(laid.clip(ef_idx), None);
    assert_eq!(laid.content_size(SCROLL).unwrap()[1].raw() >> 16, 60);
    // SpaceBetween with two flow children (B1, B2) puts B2's right edge at 400 (ignoring ELEM_WORLD).
    let b2 = laid.rect(B2).unwrap().to_px();
    assert_eq!(b2[0] + b2[2], 400);
    // Hit test at element center returns None (does not consume pointer/touch).
    let center = Vec2Fx::new(Fx::from_int(820), Fx::from_int(360));
    assert_eq!(laid.hit(center, false), None);
    assert_eq!(laid.hit(center, true), None);
    // describe_ui includes Element's label.
    assert!(describe_ui(&tree, &laid, &strings).contains("Map Tile"));

    // Without camera, Frame::World Element is flagged unprojected and exposes bounds: None in A11yTree.
    let (no_cam, _) = layout(&tree, &Theme::default(), &env, &strings, &view, None);
    assert!(no_cam.is_unprojected(tree.index(ELEM_WORLD).unwrap()));
    let a11y = A11yTree::build(&tree, &no_cam, &env, &strings, &view, None, &[]);
    assert_eq!(a11y.node(A11yId::widget(ELEM_WORLD)).unwrap().bounds, None);

    // Focusing an Element inside a screen emits zero widget/focus-ring draw items for that Element.
    state.only_elem = true;
    let mut ctx = TickCtx::new(1, 0);
    let pre = UiTree::of::<TestGame>(&state);
    state
        .ui
        .apply(&pre, Some(UiAction::Focus(ELEM_FOC)), &mut ctx);
    let t_only = UiTree::of::<TestGame>(&state);
    let (l_only, _) = layout(
        &t_only,
        &Theme::default(),
        &env,
        &strings,
        &view,
        Some(&cam),
    );
    assert_eq!(t_only.focus(), Some(ELEM_FOC));
    let mut out = DrawList::default();
    draw(
        &t_only,
        &l_only,
        &Theme::default(),
        &env,
        &strings,
        &view,
        &mut out,
    );
    assert!(
        out.items().is_empty(),
        "focused Element must emit 0 draw items, got {}",
        out.items().len()
    );
}

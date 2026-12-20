use fixed::Fx;
use game::a11y::{A11yRole, Politeness, SoundSide};
use game::widget::{
    Anchor, Axis, Place, Size, SliderRange, SlotContent, UiState, UiTree, t, t_args,
};
use game::{
    Atlas, AtlasSprite, ConfigError, DrawList, Game, Inputs, SpriteId, StateHasher, TickCtx, View,
    WidgetId, WorldPos,
};
use locale::{Catalog, Locale};
use serde::{Deserialize, Serialize};
use ui::a11y::{A11yAction, A11yId, A11yTree, LiveEntry};
use ui::{Strings, Theme, UiEnv, UiView, layout};

const SCR: WidgetId = WidgetId::of("scr", 0);
const BTN: WidgetId = WidgetId::of("btn", 0);
const HIDDEN_BTN: WidgetId = WidgetId::of("hidden_btn", 0);
const TOGGLE: WidgetId = WidgetId::of("tog", 0);
const SLIDER: WidgetId = WidgetId::of("sld", 0);
const BAD_SLIDER: WidgetId = WidgetId::of("bad_sld", 0);
const TABS: WidgetId = WidgetId::of("tabs", 0);
const EMPTY_TABS: WidgetId = WidgetId::of("empty_tabs", 0);
const SLOT_EMPTY: WidgetId = WidgetId::of("slot_e", 0);
const SLOT_HELD: WidgetId = WidgetId::of("slot_h", 0);
const SLOT_NO: WidgetId = WidgetId::of("slot_n", 0);
const SLOT_OK: WidgetId = WidgetId::of("slot_o", 0);
const FIELD: WidgetId = WidgetId::of("field", 0);
const ELEM: WidgetId = WidgetId::of("elem", 0);
const SCROLL: WidgetId = WidgetId::of("scroll", 0);

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[AtlasSprite {
        name: "s",
        first: 0,
        frames: 1,
    }],
};
const SPR: SpriteId = SpriteId::new(&ATLAS, 0);

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct DummyConfig;

#[derive(Clone, Debug, Default, Serialize)]
struct State {
    ui: UiState,
    extra_prefix: bool,
    hold_slot: bool,
}

struct TestGame;

impl Game for TestGame {
    type Config = DummyConfig;
    type State = State;
    const NAME: &'static str = "a11y_roles";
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
        ui.screen(SCR, Place::screen(Anchor::TopLeft), |n| {
            if state.extra_prefix {
                n.label("Banner");
            }
            n.column(|n| {
                n.label("Title").class("heading");
                n.label("Decorative").a11y_hidden(true);
                n.image(SPR, 0);
                n.spacer();
                n.button(BTN, t("btn.play"))
                    .a11y_description(t_args(
                        "tip.count",
                        vec![("count", game::widget::Arg::Int(3))],
                    ))
                    .expanded(true);
                n.column(|n| {
                    n.button(HIDDEN_BTN, "Still visible");
                })
                .a11y_hidden(true);
                n.toggle(TOGGLE, "Music", true);
                n.slider(
                    SLIDER,
                    "Volume",
                    Fx::from_int(5),
                    SliderRange {
                        min: Fx::ZERO,
                        max: Fx::from_int(4),
                        step: Fx::ONE,
                    },
                );
                n.slider(
                    BAD_SLIDER,
                    "Broken",
                    Fx::ONE,
                    SliderRange {
                        min: Fx::from_int(5),
                        max: Fx::from_int(1),
                        step: Fx::ONE,
                    },
                );
                n.progress(Fx::from_int(2));
                n.tabs(TABS, &["A".into(), "B".into()], 1);
                n.tabs(EMPTY_TABS, &[], 0);
                n.slot(SLOT_EMPTY, None, 1);
                let item = SlotContent {
                    sprite: SPR,
                    frame: 0,
                    count: 3,
                    tags: 2,
                };
                n.slot(SLOT_HELD, Some(item), 2).alternate();
                n.slot(SLOT_NO, None, 4);
                n.slot(SLOT_OK, None, 2);
                n.text_field(FIELD, "Ada", 40);
                n.element(ELEM, "Oak").a11y_role(A11yRole::ListItem);
                n.scroll(SCROLL, Axis::Vertical, |n| {
                    for k in 0..8 {
                        n.label(format!("Row {k}"));
                    }
                })
                .height(Size::Px(60));
            });
        });
    }
}

#[test]
fn builds_roles_overrides_values_tabs_slots_hidden_and_rtl() {
    let mut state = State {
        hold_slot: true,
        ..State::default()
    };
    let mut ctx = TickCtx::new(1, 0);
    let pre = UiTree::of::<TestGame>(&state);
    state
        .ui
        .apply(&pre, Some(game::UiAction::Activate(SLOT_HELD)), &mut ctx);
    let tree = UiTree::of::<TestGame>(&state);

    let ar = Locale::parse("ar").unwrap();
    let mut cat = Catalog::new(Locale::parse("en").unwrap());
    cat.load(
        ar.clone(),
        "ar.json",
        r#"{"btn.play":"Play AR","tip.count":{"zero":"0 items","one":"{count} item","two":"2 items","few":"{count} items","many":"{count} items","other":"{count} items"}}"#,
    )
    .unwrap();
    let env = UiEnv {
        locale: ar.clone(),
        ..UiEnv::headless()
    };
    let strings = Strings::new(Some(&cat), &ar);
    let view = UiView::new();
    let (laid, _) = layout(&tree, &Theme::default(), &env, &strings, &view, None);
    let live = [LiveEntry {
        id: A11yId::announcement(1),
        event: "hit".into(),
        text: "Hit".into(),
        side: Some(SoundSide::Left),
        politeness: Politeness::Assertive,
        remaining_ms: 2000,
    }];
    let a11y = A11yTree::build(&tree, &laid, &env, &strings, &view, Some((TABS, 0)), &live);

    assert_eq!(a11y.direction, locale::Direction::Rtl);
    assert_eq!(a11y.locale, "ar");
    let root = a11y.node(A11yId::ROOT).unwrap();
    assert!(root.actions.contains(&A11yAction::Dismiss));
    assert!(root.children.contains(&A11yId::announcement(1)));

    let btn = a11y.node(A11yId::widget(BTN)).unwrap();
    assert_eq!(btn.name, "Play AR");
    assert_eq!(btn.description.as_deref(), Some("3 items"));
    assert_eq!(btn.state.expanded, Some(true));
    assert!(a11y.node(A11yId::widget(HIDDEN_BTN)).is_some());

    let tog = a11y.node(A11yId::widget(TOGGLE)).unwrap();
    assert_eq!(tog.role, A11yRole::CheckBox);
    assert_eq!(tog.state.checked, Some(true));

    let sld = a11y.node(A11yId::widget(SLIDER)).unwrap();
    assert_eq!(sld.numeric_value, Some(4.0));
    assert_eq!(sld.numeric_max, Some(4.0));
    assert!(sld.actions.contains(&A11yAction::Increment));

    let bad = a11y.node(A11yId::widget(BAD_SLIDER)).unwrap();
    assert_eq!(bad.numeric_min, None);
    assert!(!bad.actions.contains(&A11yAction::Increment));

    let tlist = a11y.node(A11yId::widget(TABS)).unwrap();
    assert_eq!(tlist.children.len(), 2);
    let t0 = a11y.node(A11yId::tab(TABS, 0)).unwrap();
    let t1 = a11y.node(A11yId::tab(TABS, 1)).unwrap();
    assert_eq!(t0.tab_index, Some(0));
    assert!(!t0.state.selected);
    assert!(t1.state.selected);
    assert!(
        a11y.node(A11yId::widget(EMPTY_TABS))
            .unwrap()
            .children
            .is_empty()
    );

    let sh = a11y.node(A11yId::widget(SLOT_HELD)).unwrap();
    assert!(sh.state.held);
    assert!(sh.actions.contains(&A11yAction::Dismiss));
    assert!(!sh.actions.contains(&A11yAction::Activate));
    assert_eq!(sh.value.as_deref(), Some("3"));
    assert!(sh.description.as_deref().unwrap().contains("Held"));
    assert!(
        !a11y
            .node(A11yId::widget(SLOT_EMPTY))
            .unwrap()
            .actions
            .contains(&A11yAction::Activate)
    );
    assert!(
        !a11y
            .node(A11yId::widget(SLOT_NO))
            .unwrap()
            .actions
            .contains(&A11yAction::Activate)
    );
    assert!(
        a11y.node(A11yId::widget(SLOT_OK))
            .unwrap()
            .actions
            .contains(&A11yAction::Activate)
    );

    let elem = a11y.node(A11yId::widget(ELEM)).unwrap();
    assert_eq!(elem.role, A11yRole::ListItem);
    assert!(
        a11y.node(A11yId::widget(SCROLL))
            .unwrap()
            .actions
            .contains(&A11yAction::Scroll(game::UiDir::Down))
    );

    let desc = a11y.describe();
    assert!(!desc.contains("Decorative"));
    assert!(!desc.contains("image "));
}

#[test]
fn unnamed_ids_are_unique_and_stable_when_earlier_sibling_appears() {
    let base = State::default();
    let with_banner = State {
        extra_prefix: true,
        ..State::default()
    };
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let view = UiView::new();
    let build = |s: &State| {
        let t = UiTree::of::<TestGame>(s);
        let (l, _) = layout(&t, &Theme::default(), &env, &strings, &view, None);
        A11yTree::build(&t, &l, &env, &strings, &view, None, &[])
    };
    let a = build(&base);
    let b = build(&with_banner);
    // All IDs unique within each tree.
    let mut ids: Vec<_> = b.nodes.iter().map(|n| n.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), b.nodes.len());
    // Named widgets keep identical IDs and unnamed children under SCR keep ordinal from raw tree.
    assert!(b.node(A11yId::widget(BTN)).is_some());
    assert_eq!(
        a.node(A11yId::widget(BTN)).unwrap().id,
        b.node(A11yId::widget(BTN)).unwrap().id
    );
}

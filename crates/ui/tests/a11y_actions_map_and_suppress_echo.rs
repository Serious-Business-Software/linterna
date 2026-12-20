use fixed::Fx;
use game::widget::{Anchor, Axis, Place, Size, SliderRange, SlotContent, UiState, UiTree};
use game::{
    Atlas, AtlasSprite, ConfigError, DrawList, Game, Inputs, SpriteId, StateHasher, TickCtx,
    UiAction, UiDir, UiText, View, WidgetId, WorldPos,
};
use locale::{Catalog, Locale};
use serde::{Deserialize, Serialize};
use ui::a11y::{A11yAction, A11yId, A11yTree, TranslatedAction, translate_action};
use ui::{Resolver, Strings, Theme, UiCue, UiEnv, UiPointer, UiView, layout};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[AtlasSprite {
        name: "item",
        first: 0,
        frames: 1,
    }],
};

const SCR: WidgetId = WidgetId::of("scr", 0);
const SCROLL: WidgetId = WidgetId::of("scroll", 0);
const BTN: WidgetId = WidgetId::of("btn", 0);
const BTN2: WidgetId = WidgetId::of("btn2", 0);
const TOGGLE: WidgetId = WidgetId::of("toggle", 0);
const SLIDER: WidgetId = WidgetId::of("slider", 0);
const SLIDER_BAD: WidgetId = WidgetId::of("slider_bad", 0);
const TABS: WidgetId = WidgetId::of("tabs", 0);
const TABS_EMPTY: WidgetId = WidgetId::of("tabs_empty", 0);
const SLOT_FILLED: WidgetId = WidgetId::of("slot_filled", 0);
const FIELD: WidgetId = WidgetId::of("field", 0);
const ELEM: WidgetId = WidgetId::of("elem", 0);

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct DummyConfig;

#[derive(Clone, Debug, Default, Serialize)]
struct State {
    ui: UiState,
}

struct TestGame;

impl Game for TestGame {
    type Config = DummyConfig;
    type State = State;
    const NAME: &'static str = "a11y_actions";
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
        let sprite = SpriteId::new(&ATLAS, 0);
        ui.screen(SCR, Place::screen(Anchor::TopLeft), |c| {
            c.scroll(SCROLL, Axis::Vertical, |s| {
                s.button(BTN, "One").alternate();
                s.button(BTN2, "Two");
                s.toggle(TOGGLE, "Mute", false);
                s.slider(
                    SLIDER,
                    "Vol",
                    Fx::from_int(2),
                    SliderRange {
                        min: Fx::ZERO,
                        max: Fx::from_int(5),
                        step: Fx::ONE,
                    },
                );
                s.slider(
                    SLIDER_BAD,
                    "Bad",
                    Fx::ZERO,
                    SliderRange {
                        min: Fx::from_int(5),
                        max: Fx::ONE,
                        step: Fx::ONE,
                    },
                );
                s.tabs(TABS, &["A".into(), "B".into(), "C".into()], 0);
                s.tabs(TABS_EMPTY, &[], 0);
                s.slot(
                    SLOT_FILLED,
                    Some(SlotContent {
                        sprite,
                        frame: 0,
                        count: 1,
                        tags: 1,
                    }),
                    1,
                )
                .alternate();
                s.text_field(FIELD, "Name", 128);
                s.element(ELEM, "Tile")
                    .place(Place::world(
                        WorldPos::from_units(Fx::ZERO, Fx::ZERO),
                        Anchor::Center,
                    ))
                    .width(Size::Px(40))
                    .height(Size::Px(40))
                    .alternate();
                for i in 0..20u32 {
                    s.button(WidgetId::of("row", i), "Row line")
                        .height(Size::Px(40));
                }
            })
            .height(Size::Px(120))
            .width(Size::Px(240));
        });
    }
}

fn build_all(
    state: &State,
    view: &UiView,
    tab_focus: Option<(WidgetId, u16)>,
) -> (UiTree, ui::Layout, A11yTree) {
    let en = Locale::parse("en").unwrap();
    let catalog = Catalog::new(en.clone());
    let strings = Strings::new(Some(&catalog), &en);
    let theme = Theme::default();
    let env = UiEnv::headless();
    let tree = UiTree::of::<TestGame>(state);
    let (laid, _) = layout(
        &tree,
        &theme,
        &env,
        &strings,
        view,
        Some(&TestGame::view(state)),
    );
    let a11y = A11yTree::build(&tree, &laid, &env, &strings, view, tab_focus, &[]);
    (tree, laid, a11y)
}

#[test]
fn translates_controls_tabs_scroll_and_suppresses_echo() {
    let mut state = State::default();
    let tree0 = UiTree::of::<TestGame>(&state);
    state
        .ui
        .apply(&tree0, Some(UiAction::Focus(BTN)), &mut TickCtx::new(0, 0));
    let mut view = UiView::new();
    let (tree, laid, a11y) = build_all(&state, &view, None);
    let mut tab_focus = None;

    // Focus echo on already focused BTN -> None; moving to BTN2 -> Single(Focus).
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(BTN)).unwrap(),
            &A11yAction::Focus,
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::None
    );
    // When pending_focus is BTN2, focusing BTN again is NOT suppressed.
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(BTN)).unwrap(),
            &A11yAction::Focus,
            &mut view,
            &laid,
            Some(BTN2),
            &mut tab_focus,
        ),
        TranslatedAction::Single(UiAction::Focus(BTN))
    );
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(BTN)).unwrap(),
            &A11yAction::Alternate,
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::Single(UiAction::Alternate(BTN))
    );
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(ELEM)).unwrap(),
            &A11yAction::Activate,
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::Single(UiAction::Activate(ELEM))
    );
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(ELEM)).unwrap(),
            &A11yAction::Dismiss,
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::Single(UiAction::Back)
    );

    // Toggle and Slider (valid + invalid range).
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(TOGGLE)).unwrap(),
            &A11yAction::SetValue(7),
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::Single(UiAction::Set(TOGGLE, 1))
    );
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(SLIDER)).unwrap(),
            &A11yAction::Increment,
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::Single(UiAction::Set(SLIDER, Fx::from_int(3).raw()))
    );
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(SLIDER_BAD)).unwrap(),
            &A11yAction::Increment,
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::None
    );

    // Tabs (child focus sets tab_focus + focuses parent; empty tabs returns None).
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::tab(TABS, 2)).unwrap(),
            &A11yAction::Focus,
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::Single(UiAction::Focus(TABS))
    );
    assert_eq!(tab_focus, Some((TABS, 2)));
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::tab(TABS, 2)).unwrap(),
            &A11yAction::Activate,
            &mut view,
            &laid,
            Some(TABS),
            &mut tab_focus,
        ),
        TranslatedAction::Single(UiAction::Set(TABS, 2))
    );
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(TABS_EMPTY)).unwrap(),
            &A11yAction::Increment,
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::None
    );

    // Scroll walks up from row#0 to vertical SCROLL (40px down), ignores perpendicular Left.
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(WidgetId::of("row", 0))).unwrap(),
            &A11yAction::Scroll(UiDir::Left),
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::None
    );
    assert_eq!(view.scroll(SCROLL), [Fx::ZERO, Fx::ZERO]);
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(WidgetId::of("row", 0))).unwrap(),
            &A11yAction::Scroll(UiDir::Down),
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::None
    );
    assert_eq!(view.scroll(SCROLL)[1], Fx::from_int(40));

    // ScrollIntoView reveals bottom row.
    assert_eq!(
        translate_action(
            &tree,
            a11y.node(A11yId::widget(WidgetId::of("row", 19))).unwrap(),
            &A11yAction::ScrollIntoView,
            &mut view,
            &laid,
            None,
            &mut tab_focus,
        ),
        TranslatedAction::None
    );
    assert!(view.scroll(SCROLL)[1] > Fx::from_int(40));
}

#[test]
fn set_text_chunks_fence_and_atomic_queue_rejection() {
    let mut state = State::default();
    let chunk0 = UiText::new("old").unwrap();
    // Apply a non-final chunk so has_pending_text(FIELD) becomes true.
    let tree0 = UiTree::of::<TestGame>(&state);
    let mut ctx = TickCtx::new(0, 0);
    state.ui.apply(
        &tree0,
        Some(UiAction::Text {
            field: FIELD,
            chunk: chunk0,
            last: false,
        }),
        &mut ctx,
    );
    let mut view = UiView::new();
    let (tree, laid, a11y) = build_all(&state, &view, None);
    assert!(tree.has_pending_text(FIELD));
    let mut tab_focus = None;

    // 128 bytes of 4-byte UTF-8 chars -> 7 chunks (plus one extra char truncated at char boundary).
    let long = "\u{1F600}".repeat(33);
    let TranslatedAction::Text {
        field,
        chunks,
        clear_pending,
    } = translate_action(
        &tree,
        a11y.node(A11yId::widget(FIELD)).unwrap(),
        &A11yAction::SetText(long),
        &mut view,
        &laid,
        None,
        &mut tab_focus,
    )
    else {
        panic!("expected Text translation");
    };
    assert_eq!(field, FIELD);
    assert_eq!(chunks.len(), 7);
    assert!(clear_pending);

    // Empty string produces 1 empty chunk with last = true.
    let TranslatedAction::Text {
        chunks: empty_chunks,
        ..
    } = translate_action(
        &tree,
        a11y.node(A11yId::widget(FIELD)).unwrap(),
        &A11yAction::SetText(String::new()),
        &mut view,
        &laid,
        None,
        &mut tab_focus,
    )
    else {
        panic!("expected empty Text translation");
    };
    assert_eq!(empty_chunks.len(), 1);

    // Fill resolver queue so the 7+1 batch does not fit -> atomic rejection leaves queue intact.
    let mut resolver = Resolver::new();
    for _ in 0..9 {
        assert_eq!(resolver.queue_a11y_action(UiAction::Activate(BTN)), None);
    }
    assert_eq!(resolver.queued(), 9);
    assert_eq!(
        resolver.queue_a11y_text(FIELD, &chunks, true, &mut view),
        Some(UiCue::DropRejected(FIELD))
    );
    assert_eq!(resolver.queued(), 9);

    // With room for 8 (1 fence + 7 chunks), batch succeeds and pending focus fence protection works.
    let mut r2 = Resolver::new();
    assert_eq!(r2.queue_a11y_action(UiAction::Activate(BTN)), None);
    assert_eq!(r2.queue_a11y_text(FIELD, &chunks, true, &mut view), None);
    assert_eq!(r2.queued(), 9);
    assert_eq!(r2.pending_focus(), Some(FIELD));
    // A subsequent Focus(BTN2) must NOT overwrite the Focus(FIELD) fence before Text chunks.
    assert_eq!(r2.queue_a11y_action(UiAction::Focus(BTN2)), None);
    assert_eq!(r2.queued(), 10);
    assert_eq!(r2.pending_focus(), Some(BTN2));

    // Resolve verifies no duplicate DropRejected cue from earlier rejected batch.
    let mut inputs = Inputs::default();
    let cues = resolver.resolve(
        &tree,
        &laid,
        &UiEnv::headless(),
        &mut view,
        UiPointer::default(),
        &[],
        &[],
        &mut inputs,
    );
    assert!(cues.iter().all(|c| !matches!(c, UiCue::DropRejected(_))));
}

//! Lane U-5, the first part of its row: `UiView` hover, press and scroll with the focus kept visible (Fixed rules 10
//! and 18). The pointer over a widget hovers it, with one `UiCue::Hover` each time a new widget is hovered while no
//! button is held; a held press shows the pressed widget until it is released or the pointer leaves it; the wheel
//! scrolls the scroll area under the pointer by 40 virtual pixels a notch, held to its content, with a
//! `UiCue::Scroll`; and when the focus moves to a widget inside a scroll area, its offset moves the least that shows
//! the widget whole. None of it reaches the recorded input.

mod support;

use fixed::{Fx, Vec2Fx};
use game::mouse_buttons::LEFT;
use game::session::Session;
use game::widget::{Anchor, Place, Role, Size, ui_tick};
use game::{
    ConfigError, DrawItem, DrawList, Game, Inputs, Rgba, StateHasher, TickCtx, UiAction, UiState,
    UiTree, View, WidgetId,
};
use serde::Serialize;
use support::*;
use ui::{
    Contrast, Layout, Resolver, Strings, Theme, UiCue, UiEnv, UiPointer, UiView, WidgetState, draw,
    layout,
};

fn at(p: [i32; 2]) -> Vec2Fx {
    Vec2Fx::new(Fx(p[0] << 16), Fx(p[1] << 16))
}

fn pointer(p: [i32; 2], buttons: u8, wheel: i16) -> UiPointer {
    UiPointer {
        pos: Some(at(p)),
        buttons,
        wheel,
    }
}

fn lay(tree: &UiTree, view: &UiView) -> Layout {
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    layout(tree, &Theme::default(), &env, &strings, view, None).0
}

fn centre(out: &Layout, id: WidgetId) -> [i32; 2] {
    let [x, y, w, h] = out.rect(id).unwrap().to_px();
    [x + w / 2, y + h / 2]
}

/// One resolve of `p` on `tree`; the cues, with the recorded input checked untouched.
fn feed(r: &mut Resolver, view: &mut UiView, tree: &UiTree, p: UiPointer) -> Vec<UiCue> {
    let out = lay(tree, view);
    let mut inputs = Inputs::default();
    let cues = r.resolve(
        tree,
        &out,
        &UiEnv::headless(),
        view,
        p,
        &[],
        &[],
        &mut inputs,
    );
    assert_eq!(inputs.players, Inputs::default().players);
    assert_eq!(inputs.mouse, None);
    cues
}

const NONE: [UiCue; 0] = [];

fn screen(name: &str) -> ShowState {
    every_screen()
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, s)| s)
        .unwrap()
}

#[test]
fn hovering_cues_each_new_widget_and_records_nothing() {
    let tree = UiTree::of::<Showcase>(&start());
    let (mut r, mut view) = (Resolver::new(), UiView::new());
    let out = lay(&tree, &view);
    let (play, settings) = (centre(&out, PLAY), centre(&out, SETTINGS));
    let mut cue = |view: &mut UiView, p| feed(&mut r, view, &tree, p);
    assert_eq!(cue(&mut view, pointer(play, 0, 0)), [UiCue::Hover(PLAY)]);
    assert_eq!(view.hover(), Some(PLAY));
    assert_eq!(cue(&mut view, pointer(play, 0, 0)), NONE);
    assert_eq!(
        cue(&mut view, pointer(settings, 0, 0)),
        [UiCue::Hover(SETTINGS)]
    );
    assert_eq!(cue(&mut view, pointer([10, 10], 0, 0)), NONE);
    assert_eq!(view.hover(), None);
    assert_eq!(cue(&mut view, UiPointer::default()), NONE);
    assert_eq!(cue(&mut view, pointer(play, 0, 0)), [UiCue::Hover(PLAY)]);
    // While a button is held the hover follows the pointer without a sound.
    assert_eq!(cue(&mut view, pointer(play, LEFT, 0)), NONE);
    assert_eq!(cue(&mut view, pointer(settings, LEFT, 0)), NONE);
    assert_eq!(view.hover(), Some(SETTINGS));
    assert_eq!(cue(&mut view, pointer(settings, 0, 0)), NONE);
}

fn fills(list: &DrawList, color: Rgba) -> usize {
    list.items()
        .iter()
        .filter(|(_, _, i)| matches!(i, DrawItem::Fill { color: c, .. } if *c == color))
        .count()
}

fn drawn(tree: &UiTree, view: &UiView) -> DrawList {
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let theme = Theme::default();
    let out = lay(tree, view);
    let mut list = DrawList::default();
    draw(tree, &out, &theme, &env, &strings, view, &mut list);
    list
}

#[test]
fn a_held_press_and_the_hover_draw_their_styles() {
    let tree = UiTree::of::<Showcase>(&start());
    let theme = Theme::default();
    let look = |s| {
        theme
            .style(Role::Button, None, s, Contrast::Normal)
            .fill
            .unwrap()
    };
    let (pressed, hovered) = (look(WidgetState::Pressed), look(WidgetState::Hovered));
    let (mut r, mut view) = (Resolver::new(), UiView::new());
    let out = lay(&tree, &view);
    let (settings, rename) = (centre(&out, SETTINGS), centre(&out, RENAME));
    let plain = drawn(&tree, &UiView::new());

    feed(&mut r, &mut view, &tree, pointer(rename, 0, 0));
    assert_eq!(view.pressed(), None);
    let list = drawn(&tree, &view);
    assert_eq!(fills(&list, hovered), fills(&plain, hovered) + 1);

    feed(&mut r, &mut view, &tree, pointer(settings, LEFT, 0));
    assert_eq!(view.pressed(), Some(SETTINGS));
    let list = drawn(&tree, &view);
    assert_eq!(fills(&list, pressed), fills(&plain, pressed) + 1);
    assert_eq!(list.items().len(), plain.items().len(), "a 1 wide border");

    feed(&mut r, &mut view, &tree, pointer([10, 10], LEFT, 0));
    assert_eq!(view.pressed(), None, "the pointer left the pressed widget");
    feed(&mut r, &mut view, &tree, pointer(settings, LEFT, 0));
    assert_eq!(view.pressed(), Some(SETTINGS), "and came back while held");
    feed(&mut r, &mut view, &tree, pointer(settings, 0, 0));
    assert_eq!(view.pressed(), None);
    r.blur(&mut view);
    assert_eq!((view.hover(), view.pressed()), (None, None));
}

#[test]
fn the_wheel_scrolls_the_area_under_the_pointer() {
    let tree = UiTree::of::<Showcase>(&screen("settings_controls"));
    let (mut r, mut view) = (Resolver::new(), UiView::new());
    let out = lay(&tree, &view);
    let list = centre(&out, CONTROLS);
    let room = out.rect(CONTROLS).unwrap().to_px()[3];
    let max = (out.content_size(CONTROLS).unwrap()[1].0 >> 16) - room;
    assert!(max > 80, "{max}");
    let scrolled = |view: &UiView| view.scroll(CONTROLS)[1].0 >> 16;
    let scroll = [UiCue::Scroll(CONTROLS)];

    assert_eq!(feed(&mut r, &mut view, &tree, pointer(list, 0, -1)), scroll);
    assert_eq!(scrolled(&view), 40);
    assert_eq!(feed(&mut r, &mut view, &tree, pointer(list, 0, -1)), scroll);
    assert_eq!(scrolled(&view), 80);
    assert_eq!(feed(&mut r, &mut view, &tree, pointer(list, 0, 3)), scroll);
    assert_eq!(scrolled(&view), 0);
    assert_eq!(feed(&mut r, &mut view, &tree, pointer(list, 0, 1)), NONE);
    assert_eq!(
        feed(&mut r, &mut view, &tree, pointer(list, 0, -100)),
        scroll
    );
    assert_eq!(scrolled(&view), max);
    assert_eq!(feed(&mut r, &mut view, &tree, pointer(list, 0, -1)), NONE);
    let title = out.rect_at(2).to_px();
    let off = [title[0] + 4, title[1] + 4];
    assert_eq!(feed(&mut r, &mut view, &tree, pointer(off, 0, 5)), NONE);
    assert_eq!(scrolled(&view), max, "the wheel off the list moves nothing");
}

const LIST: WidgetId = WidgetId::of("picks", 0);

fn row(i: u32) -> WidgetId {
    WidgetId::of("picks.row", i)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct PickState {
    ui: UiState,
}

struct Picks;

impl Game for Picks {
    type Config = ();
    type State = PickState;
    const NAME: &'static str = "picks";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<PickState, ConfigError> {
        Ok(PickState {
            ui: UiState::default(),
        })
    }

    fn tick(state: &mut PickState, inputs: &Inputs, ctx: &mut TickCtx) {
        ui_tick::<Picks>(state, inputs, ctx, |s| &mut s.ui);
    }

    fn hash(state: &PickState, h: &mut StateHasher) {
        state.ui.hash_into(h);
    }

    fn draw(_state: &PickState, _out: &mut DrawList) {}

    fn view(_state: &PickState) -> View {
        View {
            center: Default::default(),
            half_height: Fx::from_int(8),
        }
    }

    fn ui(state: &PickState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(
            WidgetId::of("picks.root", 0),
            Place::screen(Anchor::TopLeft),
            |n| {
                n.list(LIST, |n| {
                    for i in 0..10 {
                        n.button(row(i), format!("Row {i}")).width(Size::Fill(1));
                    }
                })
                .width(Size::Px(300))
                .height(Size::Px(200))
                .gap(4);
            },
        );
        ui.capture_navigation(true);
    }
}

/// Steps the picks game with `action` resolved through `r`; the list's offset after.
fn pick(
    s: &mut Session<Picks>,
    r: &mut Resolver,
    view: &mut UiView,
    action: Option<UiAction>,
) -> i32 {
    let tree = UiTree::of::<Picks>(s.state());
    let out = lay(&tree, view);
    let mut inputs = Inputs {
        ui: action,
        ..Inputs::default()
    };
    r.resolve(
        &tree,
        &out,
        &UiEnv::headless(),
        view,
        UiPointer::default(),
        &[],
        &[],
        &mut inputs,
    );
    assert_eq!(inputs.ui, action, "the action is recorded as it came");
    s.step(&inputs);
    view.scroll(LIST)[1].0 >> 16
}

/// Whether `id` is shown whole inside the list, laid out with `view`.
fn whole(s: &Session<Picks>, view: &UiView, id: WidgetId) -> bool {
    let out = lay(&UiTree::of::<Picks>(s.state()), view);
    let [_, ly, _, lh] = out.rect(LIST).unwrap().to_px();
    let [_, y, _, h] = out.rect(id).unwrap().to_px();
    y >= ly && y + h <= ly + lh
}

#[test]
fn a_moved_focus_scrolls_the_least_that_shows_it_whole() {
    let mut s = Session::<Picks>::new((), 1, 16).unwrap();
    let (mut r, mut view) = (Resolver::new(), UiView::new());
    let start = lay(&UiTree::of::<Picks>(s.state()), &view);
    let [_, top, _, room] = start.rect(LIST).unwrap().to_px();
    let bottom = |i: u32| {
        let [_, y, _, h] = start.rect(row(i)).unwrap().to_px();
        y + h - top - room
    };
    let rel = |i: u32| start.rect(row(i)).unwrap().to_px()[1] - top;
    assert!(!whole(&s, &view, row(8)));

    assert_eq!(
        pick(&mut s, &mut r, &mut view, Some(UiAction::Focus(row(8)))),
        bottom(8)
    );
    assert!(whole(&s, &view, row(8)));
    assert_eq!(pick(&mut s, &mut r, &mut view, None), bottom(8), "it stays");
    assert_eq!(
        pick(&mut s, &mut r, &mut view, Some(UiAction::Focus(row(9)))),
        bottom(9)
    );
    assert_eq!(
        pick(&mut s, &mut r, &mut view, Some(UiAction::Focus(row(5)))),
        rel(5)
    );
    assert!(whole(&s, &view, row(5)));
    assert_eq!(
        pick(&mut s, &mut r, &mut view, Some(UiAction::Focus(row(0)))),
        0
    );

    // Scrolled away by hand, the focus is not pulled back until it moves again.
    let tree = UiTree::of::<Picks>(s.state());
    let list = centre(&lay(&tree, &view), LIST);
    feed(&mut r, &mut view, &tree, pointer(list, 0, -100));
    let far = view.scroll(LIST)[1].0 >> 16;
    assert_eq!(far, bottom(9));
    assert_eq!(pick(&mut s, &mut r, &mut view, None), far);
    assert_eq!(
        pick(&mut s, &mut r, &mut view, Some(UiAction::Focus(row(1)))),
        rel(1)
    );
}

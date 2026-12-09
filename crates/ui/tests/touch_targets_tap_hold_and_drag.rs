//! Conformance test 28 of the UI toolkit contract (Fixed rule 10): touch hit areas grow to at least 48 by 48,
//! clipped from their neighbours' own rectangles; a tap acts on release over the widget it started on; a 300 ms
//! hold shows the tooltip and, on a filled slot, starts a drag that records one `Move` when lifted over another
//! slot; moving away and cancelling record nothing.

mod support;

use fixed::{Fx, Vec2Fx};
use game::session::Session;
use game::widget::{Anchor, Place, Size};
use game::{Inputs, UiAction, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{
    Layout, Resolver, Strings, Theme, TouchPhase, UiCue, UiEnv, UiPointer, UiRect, UiTouch, UiView,
    layout,
};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn at([x, y]: [i32; 2]) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn centre(laid: &Layout, id: WidgetId) -> [i32; 2] {
    let [x, y, w, h] = laid.rect(id).expect("laid out").to_px();
    [x + w / 2, y + h / 2]
}

fn touch(phase: TouchPhase, pos: [i32; 2]) -> UiTouch {
    UiTouch {
        id: 7,
        phase,
        pos: at(pos),
    }
}

const A: WidgetId = WidgetId::of("touch.a", 0);
const B: WidgetId = WidgetId::of("touch.b", 0);
const C: WidgetId = WidgetId::of("touch.c", 0);
const BIG: WidgetId = WidgetId::of("touch.big", 0);

/// Three 32 by 32 slots 4 apart, and a button well below them.
fn small_targets() -> (UiTree, Layout) {
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("touch", 0),
        Place::screen(Anchor::TopLeft).offset(100, 100),
        |n| {
            n.column(|n| {
                n.row(|n| {
                    for id in [A, B, C] {
                        n.slot(id, None, 0).width(Size::Px(32)).height(Size::Px(32));
                    }
                })
                .gap(4);
                n.button(BIG, "Big");
            })
            .gap(40);
        },
    );
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let theme = Theme::default();
    let (laid, _) = layout(&tree, &theme, &env, &strings, &UiView::new(), None);
    (tree, laid)
}

#[test]
fn touch_areas_grow_to_48_and_stop_at_neighbours() {
    let (_, laid) = small_targets();
    assert_eq!(laid.rect(A), Some(UiRect::px(100, 100, 32, 32)));
    let area = |id: WidgetId| laid.hit(at(centre(&laid, id)), true).unwrap().touch_rect;
    assert_eq!(area(A), UiRect::px(92, 92, 44, 48), "cut at B's left edge");
    assert_eq!(
        area(B),
        UiRect::px(132, 92, 40, 48),
        "cut at both neighbours"
    );
    assert_eq!(
        area(C),
        UiRect::px(168, 92, 44, 48),
        "cut at B's right edge"
    );
    assert_eq!(area(BIG), laid.rect(BIG).unwrap(), "already large enough");
    let hit = |p: [i32; 2], touch: bool| laid.hit(at(p), touch).map(|h| h.id);
    assert_eq!(hit([95, 110], true), Some(A));
    assert_eq!(
        hit([95, 110], false),
        None,
        "a mouse uses the real rectangle"
    );
    assert_eq!(
        hit([110, 136], true),
        Some(A),
        "below, inside the grown height"
    );
    assert_eq!(hit([110, 140], true), None);
    assert_eq!(hit([150, 95], true), Some(B));
}

/// Feeds one tick of touch events to `resolver` against a fixed tree; returns the action and cues.
fn feed(
    resolver: &mut Resolver,
    view: &mut UiView,
    tree: &UiTree,
    laid: &Layout,
    touches: &[UiTouch],
) -> (Option<UiAction>, Vec<UiCue>) {
    let mut inputs = Inputs::default();
    let env = UiEnv::headless();
    let cues = resolver.resolve(
        tree,
        laid,
        &env,
        view,
        UiPointer::default(),
        touches,
        &[],
        &mut inputs,
    );
    (inputs.ui, cues)
}

#[test]
fn a_tap_acts_on_the_widget_it_started_on() {
    let (tree, laid) = small_targets();
    let mut resolver = Resolver::new();
    let mut view = UiView::new();
    let mut run = |touches: &[UiTouch]| feed(&mut resolver, &mut view, &tree, &laid, touches).0;
    assert_eq!(run(&[touch(TouchPhase::Start, [95, 110])]), None);
    assert_eq!(run(&[]), None);
    assert_eq!(
        run(&[touch(TouchPhase::End, [96, 111])]),
        Some(UiAction::Activate(A)),
        "a tap on the grown area"
    );
    // Start and end in the same tick.
    let both = [
        touch(TouchPhase::Start, centre(&laid, BIG)),
        touch(TouchPhase::End, centre(&laid, BIG)),
    ];
    assert_eq!(run(&both), Some(UiAction::Activate(BIG)));
    // Moving more than 8 pixels is not a tap, even back over the widget.
    run(&[touch(TouchPhase::Start, [150, 110])]);
    run(&[touch(TouchPhase::Move, [150, 125])]);
    assert_eq!(run(&[touch(TouchPhase::End, [150, 110])]), None);
    // Ending over another widget is not a tap.
    run(&[touch(TouchPhase::Start, [130, 110])]);
    assert_eq!(run(&[touch(TouchPhase::End, [137, 110])]), None);
    // A cancelled touch does nothing.
    run(&[touch(TouchPhase::Start, [110, 110])]);
    assert_eq!(run(&[touch(TouchPhase::Cancel, [110, 110])]), None);
    assert_eq!(run(&[touch(TouchPhase::End, [110, 110])]), None);
}

struct Host {
    session: Session<Showcase>,
    resolver: Resolver,
    view: UiView,
    catalog: Catalog,
}

impl Host {
    fn inventory(resolver: Resolver) -> Host {
        let mut session = new_session();
        session.with_state(|s| s.screen = Screen::Inventory);
        Host {
            session,
            resolver,
            view: UiView::new(),
            catalog: catalog(),
        }
    }

    fn laid(&self) -> (UiTree, Layout) {
        let state = self.session.state();
        let tree = UiTree::of::<Showcase>(state);
        let env = UiEnv::headless();
        let strings = Strings::new(Some(&self.catalog), &env.locale);
        let theme = Theme::default();
        let (laid, _) = layout(&tree, &theme, &env, &strings, &self.view, None);
        (tree, laid)
    }

    fn centre(&self, id: WidgetId) -> [i32; 2] {
        centre(&self.laid().1, id)
    }

    /// One tick with these touch events; the recorded action and the cues.
    fn tick(&mut self, touches: &[UiTouch]) -> (Option<UiAction>, Vec<UiCue>) {
        let (tree, laid) = self.laid();
        let (action, cues) = feed(&mut self.resolver, &mut self.view, &tree, &laid, touches);
        self.session.step(&act_or_idle(action));
        let recorded = self.session.record().inputs.last().unwrap().ui;
        (recorded, cues)
    }

    /// Holds a touch still at `pos` for `ticks` ticks after its start; every recorded action and cue.
    fn hold(&mut self, pos: [i32; 2], ticks: u32) -> (Vec<UiAction>, Vec<UiCue>) {
        let (mut actions, mut cues) = (Vec::new(), Vec::new());
        let (a, c) = self.tick(&[touch(TouchPhase::Start, pos)]);
        actions.extend(a);
        cues.extend(c);
        for _ in 0..ticks {
            let (a, c) = self.tick(&[]);
            actions.extend(a);
            cues.extend(c);
        }
        (actions, cues)
    }
}

fn act_or_idle(action: Option<UiAction>) -> Inputs {
    Inputs {
        ui: action,
        ..Inputs::default()
    }
}

#[test]
fn a_300_ms_hold_shows_the_tooltip_and_starts_a_drag_on_a_filled_slot() {
    let mut host = Host::inventory(Resolver::new());
    let sword = host.centre(bag_slot(0));
    let (actions, cues) = host.hold(sword, 17);
    assert!(actions.is_empty() && cues.is_empty());
    assert_eq!(host.view.tooltip(), None, "17 ticks is not yet 300 ms");
    let (actions, cues) = host.tick(&[]);
    assert_eq!((actions, cues), (None, vec![UiCue::DragStart(bag_slot(0))]));
    assert_eq!(host.view.tooltip(), Some(bag_slot(0)));
    assert_eq!(host.view.drag(), Some((bag_slot(0), at(sword))));
    let (action, _) = host.tick(&[touch(TouchPhase::End, sword)]);
    assert_eq!(action, None, "a hold lifted in place is not a tap");
    assert_eq!((host.view.tooltip(), host.view.drag()), (None, None));

    let empty = host.centre(bag_slot(3));
    let (_, cues) = host.hold(empty, 18);
    assert!(cues.is_empty(), "an empty slot has nothing to drag");
    assert_eq!(host.view.tooltip(), Some(bag_slot(3)));
    assert_eq!(host.view.drag(), None);
}

#[test]
fn the_hold_follows_the_tick_rate() {
    let mut host = Host::inventory(Resolver::with_tick_rate(30));
    let sword = host.centre(bag_slot(0));
    host.hold(sword, 8);
    assert_eq!(host.view.tooltip(), None);
    host.tick(&[]);
    assert_eq!(host.view.tooltip(), Some(bag_slot(0)), "9 ticks at 30 Hz");
}

#[test]
fn a_held_slot_dragged_to_another_records_one_move() {
    let mut host = Host::inventory(Resolver::new());
    let (sword, empty) = (host.centre(bag_slot(0)), host.centre(bag_slot(3)));
    let (mut actions, _) = host.hold(sword, 18);
    for x in [sword[0] + 20, sword[0] + 80, empty[0]] {
        actions.extend(host.tick(&[touch(TouchPhase::Move, [x, sword[1]])]).0);
    }
    assert!(actions.is_empty());
    assert_eq!(host.view.drag(), Some((bag_slot(0), at(empty))));
    let (action, _) = host.tick(&[touch(TouchPhase::End, empty)]);
    let moved = UiAction::Move {
        from: bag_slot(0),
        to: bag_slot(3),
    };
    assert_eq!(action, Some(moved));
    let slots = &host.session.state().slots;
    assert_eq!((slots[0], slots[3].map(|i| i.kind)), (None, Some(1)));
}

#[test]
fn a_drop_the_target_refuses_or_off_any_slot_records_nothing() {
    let mut host = Host::inventory(Resolver::new());
    let (shield, hand) = (host.centre(bag_slot(1)), host.centre(HAND));
    host.hold(shield, 18);
    host.tick(&[touch(TouchPhase::Move, hand)]);
    let (action, cues) = host.tick(&[touch(TouchPhase::End, hand)]);
    assert_eq!(action, None, "the hand takes weapons, not a shield");
    assert_eq!(cues, vec![UiCue::DropRejected(bag_slot(1))]);
    host.hold(shield, 18);
    let (action, cues) = host.tick(&[touch(TouchPhase::End, [100, 100])]);
    assert_eq!(
        (action, cues),
        (None, vec![UiCue::DropRejected(bag_slot(1))])
    );
    host.hold(shield, 18);
    let (action, cues) = host.tick(&[touch(TouchPhase::Cancel, host.centre(bag_slot(4)))]);
    assert_eq!(
        (action, cues),
        (None, vec![]),
        "a cancelled drag drops nothing"
    );
    assert_eq!(host.view.drag(), None);
    assert_eq!(host.session.state().slots, start().slots);
}

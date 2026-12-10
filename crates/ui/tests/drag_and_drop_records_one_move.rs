//! Conformance test 29 of the UI toolkit contract (Fixed rules 5 and 10): dragging a filled slot with the mouse
//! (past 6 virtual pixels) or a touch (after a 300 ms hold) records exactly one `Move` when dropped on another
//! slot that takes it and nothing otherwise; the gamepad's pick, move and put down reach the same final state.

mod support;

use fixed::{Fx, Vec2Fx};
use game::buttons::{ACTION, BACK};
use game::mouse_buttons::LEFT;
use game::session::Session;
use game::{Inputs, PlayerInput, UiAction, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{
    Layout, Resolver, Strings, Theme, TouchPhase, UiCue, UiEnv, UiPointer, UiTouch, UiView, layout,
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

/// One tick of device input.
#[derive(Clone, Default)]
struct Device {
    pointer: Option<([i32; 2], u8)>,
    touches: Vec<UiTouch>,
    buttons: u16,
    axis: [i8; 2],
}

struct Host {
    session: Session<Showcase>,
    resolver: Resolver,
    view: UiView,
    catalog: Catalog,
    recorded: Vec<UiAction>,
    cues: Vec<UiCue>,
}

impl Host {
    fn inventory() -> Host {
        let mut session = new_session();
        session.with_state(|s| s.screen = Screen::Inventory);
        Host {
            session,
            resolver: Resolver::new(),
            view: UiView::new(),
            catalog: catalog(),
            recorded: Vec::new(),
            cues: Vec::new(),
        }
    }

    fn laid(&self) -> (UiTree, Layout) {
        let tree = UiTree::of::<Showcase>(self.session.state());
        let env = UiEnv::headless();
        let strings = Strings::new(Some(&self.catalog), &env.locale);
        let theme = Theme::default();
        let (laid, _) = layout(&tree, &theme, &env, &strings, &self.view, None);
        (tree, laid)
    }

    fn centre(&self, id: WidgetId) -> [i32; 2] {
        let [x, y, w, h] = self.laid().1.rect(id).unwrap().to_px();
        [x + w / 2, y + h / 2]
    }

    fn tick(&mut self, d: Device) {
        let (tree, laid) = self.laid();
        let pointer = d
            .pointer
            .map_or(UiPointer::default(), |(p, buttons)| UiPointer {
                pos: Some(at(p)),
                buttons,
                wheel: 0,
            });
        let mut inputs = Inputs::default();
        inputs.players[0] = PlayerInput {
            axis: d.axis,
            buttons: d.buttons,
        };
        let env = UiEnv::headless();
        let cues = self.resolver.resolve(
            &tree,
            &laid,
            &env,
            &mut self.view,
            pointer,
            &d.touches,
            &[],
            &mut inputs,
        );
        self.cues.extend(cues);
        self.session.step(&inputs);
        self.recorded
            .extend(self.session.record().inputs.last().unwrap().ui);
    }

    fn mouse(&mut self, p: [i32; 2], buttons: u8) {
        self.tick(Device {
            pointer: Some((p, buttons)),
            ..Device::default()
        });
    }

    /// Presses on `from`, moves through `path` holding the button, and releases at the last point.
    fn mouse_drag(&mut self, from: [i32; 2], path: &[[i32; 2]]) {
        self.mouse(from, LEFT);
        for &p in path {
            self.mouse(p, LEFT);
        }
        self.mouse(*path.last().unwrap(), 0);
    }

    fn touch(&mut self, phase: TouchPhase, p: [i32; 2]) {
        self.tick(Device {
            touches: vec![UiTouch {
                id: 1,
                phase,
                pos: at(p),
            }],
            ..Device::default()
        });
    }

    fn pad(&mut self, buttons: u16, axis: [i8; 2]) {
        self.tick(Device {
            buttons,
            axis,
            ..Device::default()
        });
        self.tick(Device::default());
    }
}

fn moved(from: WidgetId, to: WidgetId) -> UiAction {
    UiAction::Move { from, to }
}

/// The inventory after the sword moves from slot 0 to slot 3.
fn sword_in_slot_3() -> [Option<Item>; SLOTS] {
    let mut slots = start().slots;
    slots.swap(0, 3);
    slots
}

#[test]
fn a_mouse_drag_records_one_move() {
    let mut host = Host::inventory();
    let (a, b) = (host.centre(bag_slot(0)), host.centre(bag_slot(3)));
    host.mouse_drag(a, &[[a[0] + 3, a[1]], [a[0] + 7, a[1]], b]);
    assert_eq!(host.cues, vec![UiCue::DragStart(bag_slot(0))]);
    assert_eq!(host.view.drag(), None, "the ghost goes on release");
    assert_eq!(host.recorded, vec![moved(bag_slot(0), bag_slot(3))]);
    assert_eq!(host.session.state().slots, sword_in_slot_3());
}

#[test]
fn the_ghost_follows_the_mouse_after_6_pixels() {
    let mut host = Host::inventory();
    let a = host.centre(bag_slot(0));
    host.mouse(a, LEFT);
    host.mouse([a[0] + 6, a[1]], LEFT);
    assert_eq!(host.view.drag(), None, "6 pixels is still a click");
    host.mouse([a[0] + 5, a[1] + 4], LEFT);
    assert_eq!(
        host.view.drag(),
        Some((bag_slot(0), at([a[0] + 5, a[1] + 4])))
    );
    host.mouse([300, 300], LEFT);
    assert_eq!(host.view.drag(), Some((bag_slot(0), at([300, 300]))));
}

#[test]
fn a_mouse_drop_anywhere_else_records_nothing() {
    let mut host = Host::inventory();
    let (shield, hand) = (host.centre(bag_slot(1)), host.centre(HAND));
    host.mouse_drag(shield, &[hand]);
    host.mouse_drag(shield, &[[100, 100]]);
    host.mouse_drag(shield, &[[100, 100], shield]);
    let empty = host.centre(bag_slot(4));
    host.mouse_drag(empty, &[shield]);
    assert_eq!(host.recorded, vec![], "{:?}", host.recorded);
    let rejected = UiCue::DropRejected(bag_slot(1));
    assert_eq!(host.cues.iter().filter(|&&c| c == rejected).count(), 3);
    assert_eq!(host.session.state().slots, start().slots);
}

#[test]
fn a_click_without_dragging_still_picks_up() {
    let mut host = Host::inventory();
    let a = host.centre(bag_slot(0));
    host.mouse_drag(a, &[[a[0] + 4, a[1]]]);
    assert_eq!(host.recorded, vec![UiAction::Activate(bag_slot(0))]);
    assert_eq!(host.session.state().ui.held(), Some(bag_slot(0)));
}

#[test]
fn a_touch_drag_records_one_move() {
    let mut host = Host::inventory();
    let (a, b) = (host.centre(bag_slot(0)), host.centre(bag_slot(3)));
    host.touch(TouchPhase::Start, a);
    for _ in 0..18 {
        host.tick(Device::default());
    }
    host.touch(TouchPhase::Move, [a[0] + 40, a[1]]);
    host.touch(TouchPhase::Move, b);
    host.touch(TouchPhase::End, b);
    assert_eq!(host.recorded, vec![moved(bag_slot(0), bag_slot(3))]);
    assert_eq!(host.session.state().slots, sword_in_slot_3());
}

#[test]
fn a_touch_that_moves_before_the_hold_drags_nothing() {
    let mut host = Host::inventory();
    let (a, b) = (host.centre(bag_slot(0)), host.centre(bag_slot(3)));
    host.touch(TouchPhase::Start, a);
    host.touch(TouchPhase::Move, b);
    for _ in 0..20 {
        host.tick(Device::default());
    }
    host.touch(TouchPhase::End, b);
    assert_eq!(host.recorded, vec![]);
    assert_eq!(host.cues, vec![]);
}

#[test]
fn the_gamepad_picks_moves_and_puts_down() {
    let mut host = Host::inventory();
    host.pad(ACTION, [0, 0]);
    assert_eq!(host.session.state().ui.held(), Some(bag_slot(0)));
    for _ in 0..3 {
        host.pad(0, [1, 0]);
    }
    host.pad(ACTION, [0, 0]);
    assert_eq!(host.session.state().ui.held(), None);
    assert_eq!(host.session.state().slots, sword_in_slot_3());
    let moves = host
        .recorded
        .iter()
        .filter(|a| matches!(a, UiAction::Activate(_)))
        .count();
    assert_eq!(moves, 2, "a pick and a move: {:?}", host.recorded);

    host.pad(ACTION, [0, 0]);
    assert_eq!(host.session.state().ui.held(), Some(bag_slot(3)));
    host.pad(BACK, [0, 0]);
    assert_eq!(host.session.state().ui.held(), None, "put down");
    assert_eq!(
        host.session.state().screen,
        Screen::Inventory,
        "back only put down"
    );
    assert_eq!(host.session.state().slots, sword_in_slot_3());
}

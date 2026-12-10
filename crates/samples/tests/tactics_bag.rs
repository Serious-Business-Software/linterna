//! The tactics sample's bag: a modal grid of slots and a hand that takes only weapons. Items move with a mouse drag
//! (resolved as a host resolves it into one recorded `Move`), or with recorded actions; a herb heals on its
//! alternate action; a stone in the hand makes attacks hit harder.

use linterna::game::mouse_buttons::LEFT;
use linterna::game::widget::Rejection;
use linterna::prelude::*;
use linterna::ui::{Resolver, Strings, Theme, UiEnv, UiPointer, UiView, layout};
use samples::tactics::*;

fn session() -> Session<Tactics> {
    Session::new(TacticsConfig::default(), 1, 30).unwrap()
}

fn act(s: &mut Session<Tactics>, action: UiAction) -> Option<Rejection> {
    s.step(&Inputs {
        ui: Some(action),
        ..Inputs::default()
    });
    s.ui_rejection()
}

fn open_bag(s: &mut Session<Tactics>) {
    assert_eq!(act(s, UiAction::Activate(pick(0))), None);
    assert_eq!(act(s, UiAction::Activate(ITEMS)), None);
    assert!(s.state().bag_open);
}

/// Steps one tick with the mouse at the middle of widget `id`, holding `buttons`, through a host's resolver.
fn mouse(
    s: &mut Session<Tactics>,
    resolver: &mut Resolver,
    view: &mut UiView,
    id: WidgetId,
    buttons: u8,
) {
    let state = s.state();
    let tree = UiTree::of::<Tactics>(state);
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let camera = Tactics::view(state);
    let (laid, _) = layout(
        &tree,
        &Theme::default(),
        &env,
        &strings,
        view,
        Some(&camera),
    );
    let [x, y, w, h] = laid.rect(id).unwrap().to_px();
    let pointer = UiPointer {
        pos: Some(Vec2Fx::new(
            Fx::from_int(x + w / 2),
            Fx::from_int(y + h / 2),
        )),
        buttons,
        wheel: 0,
    };
    let mut inputs = Inputs::default();
    resolver.resolve(&tree, &laid, &env, view, pointer, &[], &[], &mut inputs);
    s.step(&inputs);
}

#[test]
fn the_bag_is_a_modal_with_the_starting_items() {
    let mut s = session();
    open_bag(&mut s);
    let tree = UiTree::of::<Tactics>(s.state());
    assert!(tree.get(bag_slot(23)).is_some() && tree.get(bag_slot(24)).is_none());
    assert_eq!(
        tree.get(bag_slot(1)).unwrap().slot,
        Some(Item::Stone.content())
    );
    assert_eq!(tree.get(HAND).unwrap().slot, None);
    assert_eq!(
        act(&mut s, UiAction::Activate(END_TURN)),
        Some(Rejection::OutOfScope)
    );
    assert_eq!(act(&mut s, UiAction::Back), None);
    assert!(!s.state().bag_open);
}

#[test]
fn a_mouse_drag_records_one_move_into_the_hand() {
    let mut s = session();
    open_bag(&mut s);
    let (mut resolver, mut view) = (Resolver::with_tick_rate(Tactics::TICK_RATE), UiView::new());
    let start = s.tick_index() as usize;
    mouse(&mut s, &mut resolver, &mut view, bag_slot(1), LEFT);
    mouse(&mut s, &mut resolver, &mut view, HAND, LEFT);
    mouse(&mut s, &mut resolver, &mut view, HAND, 0);
    let recorded: Vec<UiAction> = s.record().inputs[start..]
        .iter()
        .filter_map(|i| i.ui)
        .collect();
    let moved = UiAction::Move {
        from: bag_slot(1),
        to: HAND,
    };
    assert!(recorded.contains(&moved), "{recorded:?}");
    assert_eq!(s.state().slots[1], None);
    assert_eq!(s.state().slots.last(), Some(&Some(Item::Stone)));
}

#[test]
fn the_hand_refuses_what_is_not_a_weapon() {
    let mut s = session();
    open_bag(&mut s);
    let herb = UiAction::Move {
        from: bag_slot(0),
        to: HAND,
    };
    assert_eq!(act(&mut s, herb), Some(Rejection::NotAccepted));
    let swap = UiAction::Move {
        from: bag_slot(2),
        to: bag_slot(5),
    };
    assert_eq!(act(&mut s, swap), None);
    assert_eq!(s.state().slots[5], Some(Item::Coins(40)));
}

#[test]
fn a_herb_heals_and_a_stone_hits_harder() {
    let mut s = session();
    s.with_state(|state| state.units[0].hp = 4);
    open_bag(&mut s);
    assert_eq!(act(&mut s, UiAction::Alternate(bag_slot(0))), None);
    assert_eq!(s.state().units[0].hp, 7);
    assert_eq!(s.state().slots[0], Some(Item::Herb(2)));
    let stone = UiAction::Move {
        from: bag_slot(1),
        to: HAND,
    };
    assert_eq!(act(&mut s, stone), None);
    assert_eq!(act(&mut s, UiAction::Activate(CLOSE)), None);
    // Walk an enemy up to Ada and attack it.
    s.with_state(|state| state.units[3].tile = [2, 1]);
    assert_eq!(s.state().target(0), Some(3));
    let hp = s.state().units[3].hp;
    assert_eq!(act(&mut s, UiAction::Activate(ATTACK)), None);
    assert_eq!(act(&mut s, UiAction::Activate(YES)), None);
    assert_eq!(s.state().units[3].hp, hp - 6);
}

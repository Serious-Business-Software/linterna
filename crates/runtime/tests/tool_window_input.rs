//! What the game sees while a tool holds it, and while the list of tools is up (contract rules 22 and 23).

mod tool_panel_rig;

use fixed::WorldPos;
use game::{DrawItem, DrawList, ScreenSetup, Space};
use runtime::input::{DeviceEvent as D, HostEvent, KeyCode, MouseButton, TextEvent};
use runtime::tool_window::{Held, Pick, ToolList};
use tool_panel_rig::{VIEWPORT, at, device, key, left, typed};
use tools::Listed;

#[test]
fn a_game_that_is_held_gets_no_press_until_it_runs() {
    let mut held = Held::default();
    let [a, b, w] = [KeyCode::KeyA, KeyCode::KeyB, KeyCode::KeyW];
    // Pressed before, so its release is the game's to see.
    assert_eq!(held.pass(vec![key(w, true)], false), [key(w, true)]);
    let mut events = vec![key(a, true), key(b, true), key(a, false), key(w, false)];
    events.extend([left(true), at([5.0, 6.0]), device(D::WheelLines(1.0))]);
    events.extend(typed(KeyCode::KeyC, "c"));
    let seen = held.pass(events, true);
    assert_eq!(seen, [key(w, false), at([5.0, 6.0])]);
    assert_eq!(held.pass(Vec::new(), true), []);
    // Then what is still down goes down, and nothing that came and went.
    let next = held.pass(vec![key(b, false)], false);
    assert_eq!(next, [key(b, true), left(true), key(b, false)]);
    assert_eq!(held.pass(vec![left(false)], false), [left(false)]);
}

#[test]
fn a_window_that_loses_the_focus_holds_nothing() {
    let mut held = Held::default();
    let lost = device(D::Focus(false));
    let events = vec![key(KeyCode::KeyA, true), lost.clone()];
    assert_eq!(held.pass(events, true), [lost]);
    assert_eq!(held.pass(Vec::new(), false), []);
}

fn tools(count: usize) -> Vec<Listed> {
    let tool = |i| Listed {
        name: format!("tool-{i}"),
        title: format!("Tool number {i}"),
    };
    (0..count).map(tool).collect()
}

fn list(count: usize) -> ToolList {
    ToolList::new(tools(count), ScreenSetup::default(), VIEWPORT, None)
}

/// The middle of the row `row` counted from the top of the list, whose first line is its title.
fn row(list: &ToolList, row: i32) -> [f32; 2] {
    let [left, top, right, _] = list.area();
    [
        ((left + right) / 2) as f32,
        (top + 8 + 28 * (row + 1) + 14) as f32,
    ]
}

#[test]
fn the_list_is_worked_by_keyboard() {
    let mut list = list(3);
    let [up, down, enter] = [KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::Enter];
    let events = vec![key(down, true), key(down, false), key(down, true)];
    let (game, pick) = list.route(events, VIEWPORT);
    assert_eq!((game, pick, list.at()), (vec![key(down, false)], None, 2));
    // It stops at the ends.
    list.route(vec![key(down, true)], VIEWPORT);
    assert_eq!(list.at(), 2);
    list.route(vec![key(up, true)], VIEWPORT);
    let [press, text, _] = typed(enter, "\r");
    let (game, pick) = list.route(vec![press, text], VIEWPORT);
    assert_eq!((game, pick), (vec![], Some(Pick::Open("tool-1".into()))));
    let (_, pick) = list.route(vec![key(KeyCode::Escape, true)], VIEWPORT);
    assert_eq!(pick, Some(Pick::Close));
}

#[test]
fn the_list_is_worked_by_mouse_and_the_rest_is_the_games() {
    let mut list = list(3);
    let over = row(&list, 1);
    let (game, pick) = list.route(vec![at(over), left(true)], VIEWPORT);
    assert_eq!((game, pick, list.at()), (vec![], None, 1));
    let (game, pick) = list.route(vec![left(false)], VIEWPORT);
    assert_eq!((game, pick), (vec![], Some(Pick::Open("tool-1".into()))));
    // Let go on another row, or off the list, picks nothing and is not the game's either.
    for away in [row(&list, 0), [3.0, 700.0]] {
        let events = vec![at(over), left(true), at(away), left(false)];
        assert_eq!(list.route(events, VIEWPORT), (vec![], None));
    }
    let events = vec![
        at([3.0, 700.0]),
        left(true),
        at(over),
        left(false),
        key(KeyCode::KeyW, true),
        HostEvent::Text(TextEvent::Commit("w".into())),
        device(D::MouseButton(MouseButton::Right, false)),
    ];
    let mut seen = events.clone();
    seen.remove(2);
    assert_eq!(list.route(events, VIEWPORT), (seen, None));
}

#[test]
fn a_long_list_scrolls_and_stays_on_the_screen() {
    let mut list = list(100);
    let shows = |list: &ToolList| {
        let mut out = DrawList::default();
        list.draw(&mut out);
        assert!(out.duplicate_ids().is_empty());
        assert!((0..out.items().len()).all(|i| out.space(i) == Space::Screen));
        let text = |(_, _, item): &(u32, bool, DrawItem)| match item {
            DrawItem::Text { text, pos, .. } => {
                assert!(pos.delta_to(WorldPos::default()).y.raw().abs() < 720 << 16);
                text.clone()
            }
            _ => String::new(),
        };
        out.items().iter().map(text).collect::<String>()
    };
    assert!(shows(&list).contains("(tool-0)"));
    let turn = device(D::WheelLines(-1.0));
    let mut events = vec![at(row(&list, 3))];
    events.extend(vec![turn; 60]);
    list.route(events, VIEWPORT);
    let at = format!("(tool-{})", list.at());
    assert!(shows(&list).contains(&at) && !shows(&list).contains("(tool-0)"));
    let [_, top, _, bottom] = list.area();
    assert!(top >= 0 && bottom <= 720);
}

//! Draw ids: `DrawIds` hands out blocks of ids so games stop reserving ranges by hand, and a `DrawList` reports ids
//! that repeat in the same space for the same kind of item (which the renderer could not pair).

use game::draw::DrawIds;
use game::{Color, DrawItem, DrawList, Fx, Space, WorldPos};

fn dot(color: Color) -> DrawItem {
    DrawItem::Circle {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        radius: Fx::ONE,
        color,
    }
}

fn light() -> DrawItem {
    DrawItem::Light {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        radius: Fx::ONE,
        color: Color::Yellow,
        intensity: 100,
    }
}

#[test]
fn blocks_follow_one_another_from_the_first_id() {
    let mut ids = DrawIds::new(1);
    assert_eq!(ids.one(), 1);
    assert_eq!(ids.take(3), 2);
    assert_eq!(ids.one(), 5);
    assert_eq!(ids.take(0), 6);
    assert_eq!(ids.next_id(), 6);
    assert_eq!(DrawIds::default().one(), 0);
}

#[test]
fn the_same_calls_give_the_same_ids_every_tick() {
    let layout = |guards: u32| {
        let mut ids = DrawIds::new(10);
        (ids.one(), ids.take(guards), ids.take(4), ids.one())
    };
    assert_eq!(layout(2), layout(2));
    assert_eq!(layout(2), (10, 11, 13, 17));
}

#[test]
#[should_panic(expected = "no draw ids left")]
fn running_out_of_ids_panics() {
    let mut ids = DrawIds::new(u32::MAX - 1);
    ids.take(2);
}

#[test]
fn unique_ids_report_nothing() {
    let mut out = DrawList::default();
    out.push(1, false, dot(Color::Red));
    out.push(2, false, dot(Color::Red));
    out.push_in(Space::Screen, 1, false, dot(Color::Red));
    out.push(1, false, light());
    assert!(out.duplicate_ids().is_empty());
}

#[test]
fn clearing_forgets_the_ids() {
    let mut out = DrawList::default();
    out.push(1, false, dot(Color::Red));
    out.clear();
    out.push(1, false, dot(Color::Red));
    assert!(out.duplicate_ids().is_empty());
}

#[test]
fn repeated_ids_are_kept_and_reported() {
    let mut out = DrawList::default();
    out.push(7, false, dot(Color::Red));
    out.push(7, true, dot(Color::Blue));
    out.push_in(Space::Screen, 3, false, dot(Color::Red));
    out.push_in(Space::Screen, 3, false, dot(Color::Red));
    out.push_in(Space::Screen, 3, false, dot(Color::Red));
    assert_eq!(out.items().len(), 5);
    assert_eq!(out.duplicate_ids(), [(Space::World, 7), (Space::Screen, 3)]);
}

#[test]
fn keyed_ids_stay_put_when_another_item_is_left_out() {
    let screen = |blink: bool| {
        let mut out = DrawList::default();
        out.push_in(
            Space::Screen,
            DrawIds::keyed("hud/title"),
            true,
            dot(Color::Red),
        );
        if blink {
            out.push_in(
                Space::Screen,
                DrawIds::keyed("hud/press_enter"),
                true,
                dot(Color::White),
            );
        }
        out.push_in(
            Space::Screen,
            DrawIds::keyed("hud/keys"),
            true,
            dot(Color::Gray),
        );
        out.items().iter().map(|(id, ..)| *id).collect::<Vec<_>>()
    };
    let (on, off) = (screen(true), screen(false));
    assert_eq!(off, [on[0], on[2]]);
    assert!(on.iter().all(|id| id & DrawIds::KEYED != 0));
    assert_ne!(on[0], on[1]);
    // The same on every platform and build: FNV-1a with the top bit set.
    assert_eq!(DrawIds::keyed(""), 0x811c_9dc5);
    assert_eq!(DrawIds::keyed("a"), 0xe40c_292c);
    let mut block = DrawIds::new(0);
    assert_eq!(block.take(1000) & DrawIds::KEYED, 0);
}

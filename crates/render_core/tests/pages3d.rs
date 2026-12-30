//! Pages in a fixed amount of memory: which are chosen, which are loaded, and which make room.

use render_core::clusters3d::Need;
use render_core::pages3d::{Load, PageId, Pages};

const SEEN: bool = true;

/// Chooses among pages of mesh 0, each with whether it is seen and how large its error looks.
fn choose(pages: &mut Pages, needs: &[(u32, bool, f64)], room: u32, most: usize) -> Vec<Load> {
    for &(page, seen, error) in needs {
        pages.need([0, page], Need { seen, error });
    }
    pages.choose(room, most)
}

fn numbers(pages: &[PageId]) -> Vec<u32> {
    pages.iter().map(|p| p[1]).collect()
}

#[test]
fn what_is_needed_most_is_chosen_and_loaded_first() {
    let mut pages = Pages::default();
    let needs = [
        (0, SEEN, 2.0),
        (1, !SEEN, 90.0),
        (2, SEEN, f64::INFINITY),
        (3, SEEN, 5.0),
        (4, SEEN, 5.0),
        // Another camera or another copy needs it more.
        (0, SEEN, 7.0),
        (0, !SEEN, 99.0),
    ];
    let loads = choose(&mut pages, &needs, 4, 3);
    assert_eq!(numbers(pages.chosen()), [2, 0, 3, 4]);
    let load = |slot, page| Load {
        slot,
        page: [0, page],
    };
    assert_eq!(loads, [load(0, 2), load(1, 0), load(2, 3)]);
    assert_eq!((pages.slot([0, 0]), pages.slot([0, 4])), (Some(1), None));
    // The next frame loads the rest, and the one after that nothing.
    assert_eq!(choose(&mut pages, &needs, 4, 3), [load(3, 4)]);
    assert_eq!(choose(&mut pages, &needs, 4, 3), []);
    assert_eq!((pages.loaded(), pages.slot([0, 1])), (4, None));
    // Nothing is needed any more, and nothing is thrown away for that.
    assert_eq!(choose(&mut pages, &[], 4, 3), []);
    assert_eq!((pages.chosen().len(), pages.loaded()), (0, 4));
}

#[test]
fn what_was_not_needed_for_longest_makes_room() {
    let mut pages = Pages::default();
    for page in [5, 6, 7] {
        assert_eq!(choose(&mut pages, &[(page, SEEN, 2.0)], 3, 4).len(), 1);
    }
    choose(&mut pages, &[(5, SEEN, 2.0)], 3, 4);
    let loads = choose(&mut pages, &[(8, SEEN, 2.0), (7, SEEN, 2.0)], 3, 4);
    assert_eq!(
        loads,
        [Load {
            slot: 1,
            page: [0, 8]
        }]
    );
    assert_eq!((pages.slot([0, 6]), pages.slot([0, 5])), (None, Some(0)));
}

#[test]
fn what_is_chosen_depends_on_the_needs_alone() {
    let needs: Vec<_> = (0..40)
        .map(|p| (p, p % 3 > 0, f64::from(p * 17 % 23)))
        .collect();
    let mut fresh = Pages::default();
    choose(&mut fresh, &needs, 16, usize::MAX);
    let mut used = Pages::default();
    for turn in 0..50 {
        let other: Vec<_> = (0..30)
            .map(|p| (p * 2 + turn, SEEN, f64::from(p)))
            .collect();
        choose(&mut used, &other, 8 + turn % 20, turn as usize % 5);
    }
    let mut back = needs.clone();
    back.reverse();
    choose(&mut used, &back, 16, usize::MAX);
    assert_eq!(used.chosen(), fresh.chosen());
    // With no limit all that is chosen is loaded, each in a slot of its own.
    for pages in [&fresh, &used] {
        let slots = pages.chosen().iter().map(|&p| pages.slot(p).unwrap());
        let mut slots: Vec<_> = slots.collect();
        slots.sort_unstable();
        assert_eq!(slots, (0..16).collect::<Vec<_>>());
    }
}

#[test]
fn less_room_drops_pages_and_no_room_is_no_error() {
    let mut pages = Pages::default();
    let needs = [(0, SEEN, 4.0), (1, SEEN, 3.0), (2, SEEN, 2.0)];
    choose(&mut pages, &needs, 3, 4);
    choose(&mut pages, &needs, 1, 4);
    assert_eq!((pages.loaded(), pages.slot([0, 0])), (1, Some(0)));
    assert_eq!(choose(&mut pages, &needs, 0, 4), []);
    assert_eq!((pages.loaded(), pages.chosen().len()), (0, 0));
}

#[test]
fn a_page_is_dropped_when_nothing_needed_it_for_long() {
    let mut pages = Pages::default();
    choose(&mut pages, &[(0, SEEN, 2.0), (1, SEEN, 2.0)], 9, 4);
    for _ in 0..300 {
        choose(&mut pages, &[(1, SEEN, 2.0)], 9, 4);
    }
    assert!(pages.slot([0, 0]).is_some() && pages.any(0..1));
    choose(&mut pages, &[(1, SEEN, 2.0)], 9, 4);
    assert!(pages.slot([0, 0]).is_none() && !pages.any(0..1));
    assert!(pages.any(1..2) && !pages.any(2..99));
}

#[test]
fn a_broken_page_is_tried_once_and_holds_up_no_other() {
    let mut pages = Pages::default();
    let needs = [(0, SEEN, 4.0), (1, SEEN, 3.0), (2, SEEN, 2.0)];
    let first = choose(&mut pages, &needs, 3, 1)[0];
    pages.broken(first);
    assert_eq!((pages.slot([0, 0]), pages.loaded()), (None, 0));
    assert_eq!(numbers(&[choose(&mut pages, &needs, 3, 1)[0].page]), [1]);
    assert_eq!(numbers(&[choose(&mut pages, &needs, 3, 1)[0].page]), [2]);
    assert_eq!(choose(&mut pages, &needs, 3, 1), []);
    // It stays chosen, so that a picture does not depend on when the damage was found.
    assert_eq!(numbers(pages.chosen()), [0, 1, 2]);
}

//! MD-10a1: a `ModView` holds a call's facts and tables by API index (mods and runtime content contract, rule 18).

use mods::{ModApi, ModView};

fn api() -> ModApi {
    ModApi::new(1)
        .fact("x", "")
        .fact("y", "")
        .table("foes", &["hp", "speed"], 2, "")
        .table("walls", &["x"], 4, "")
}

#[test]
fn a_new_view_is_zero_and_empty() {
    let view = ModView::new(&api());
    assert_eq!((view.fact(0), view.fact(1), view.fact(9)), (0, 0, 0));
    assert_eq!((view.rows(0), view.rows(1), view.rows(9)), (0, 0, 0));
    assert_eq!(view.cell(0, 0, 0), None);
    assert_eq!(view.dropped(), 0);
}

#[test]
fn facts_and_rows_fill_by_index() {
    let mut view = ModView::new(&api());
    view.set_fact(1, -7);
    view.set_fact(5, 1);
    view.push_row(0, &[10, 3]);
    view.push_row(0, &[20]);
    view.push_row(0, &[30, 1, 99]);
    view.push_row(1, &[4, 4]);
    view.push_row(7, &[1]);
    assert_eq!((view.fact(0), view.fact(1)), (0, -7));
    assert_eq!((view.rows(0), view.rows(1)), (2, 1));
    assert_eq!(view.cell(0, 1, 0), Some(20));
    assert_eq!(view.cell(0, 1, 1), Some(0), "a missing column is 0");
    assert_eq!(view.cell(0, 0, 2), None, "past the last column");
    assert_eq!(view.cell(0, 2, 0), None, "past the last row");
    assert_eq!(view.cell(1, 0, 0), Some(4));
    assert_eq!(view.dropped(), 1, "the third foe is past max_rows");
}

#[test]
fn clones_do_not_share_writes() {
    let mut view = ModView::new(&api());
    view.set_fact(0, 1);
    let copy = view.clone();
    view.set_fact(0, 2);
    assert_eq!((copy.fact(0), view.fact(0)), (1, 2));
}

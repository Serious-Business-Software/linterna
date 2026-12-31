//! A coat that a run or a kick throws up over the waist comes down again (cloth contract, CLO-34).

mod coat_kit;

use coat_kit::{Coat, KICK, RUN, STOP};
use skel3d::ClothFeel3d;

/// Goes on to well after the kick, and says how many rows are above the waist then.
fn after_a_kick(degrees: i32) -> (Coat, usize) {
    let mut coat = Coat::new(ClothFeel3d::cloak(), degrees);
    coat.go_to(KICK - 1);
    assert_eq!(coat.rows_up(), 0, "before the kick");
    let mut most = 0;
    while coat.tick < KICK + 350 {
        coat.step();
        most = most.max(coat.rows_up());
    }
    // While the leg is up the coat is too, since a collider has the last word.
    assert!(most > 3, "{degrees}: the kick raised {most} rows");
    let up = coat.rows_up();
    (coat, up)
}

#[test]
fn a_coat_hangs_down_after_a_run() {
    let mut coat = Coat::new(ClothFeel3d::cloak(), 0);
    coat.go_to(RUN);
    assert_eq!((coat.rows_up(), coat.in_legs()), (0, 0), "after the walk");
    coat.go_to(STOP + 100);
    assert_eq!((coat.rows_up(), coat.in_legs()), (0, 0), "after the run");
}

#[test]
fn a_coat_comes_down_after_a_kick_of_90_degrees() {
    let (coat, up) = after_a_kick(90);
    assert_eq!((up, coat.in_legs()), (0, 0));
}

#[test]
fn a_coat_comes_down_after_a_kick_of_120_degrees() {
    let (coat, up) = after_a_kick(120);
    assert_eq!((up, coat.in_legs()), (0, 0));
}

#[test]
fn a_coat_comes_down_after_a_kick_of_150_degrees() {
    // So high a kick can go through the cloth, so nothing is said about the leg.
    assert_eq!(after_a_kick(150).1, 0);
}

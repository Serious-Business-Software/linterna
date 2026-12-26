//! What the page hears about play (`web::playing`): once per change, and nothing before play starts.

use web::playing::{LOADED, Playing, tell};

#[test]
fn play_is_what_is_left_when_nothing_stops_it() {
    assert_eq!(Playing::now(false, false), Playing::Playing);
    assert_eq!(Playing::now(true, false), Playing::Away);
    assert_eq!(Playing::now(false, true), Playing::Paused);
    // A paused game stays paused when the player looks away, so coming back does not count as play.
    assert_eq!(Playing::now(true, true), Playing::Paused);
}

#[test]
fn the_page_hears_each_change_once_and_no_stop_before_the_first_start() {
    assert_eq!(tell(Playing::Paused), None);
    assert_eq!(tell(Playing::Away), None);
    assert_eq!(tell(Playing::Playing), Some("linterna:playing"));
    assert_eq!(tell(Playing::Playing), None);
    assert_eq!(tell(Playing::Paused), Some("linterna:paused"));
    assert_eq!(tell(Playing::Paused), None);
    assert_eq!(tell(Playing::Away), Some("linterna:away"));
    assert_eq!(tell(Playing::Playing), Some("linterna:playing"));
}

#[test]
fn every_event_has_a_name_of_its_own() {
    let names = [
        LOADED,
        Playing::Playing.event(),
        Playing::Paused.event(),
        Playing::Away.event(),
    ];
    for (i, name) in names.iter().enumerate() {
        assert!(name.starts_with("linterna:"), "{name}");
        assert!(!names[..i].contains(name), "{name}");
    }
}

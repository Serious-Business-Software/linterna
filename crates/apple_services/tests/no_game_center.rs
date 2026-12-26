//! A program that is not an app with the `LinternaGameCenter` class in its framework has no Game Center (GS-14), so a
//! game's tests, tools and desktop builds never reach it.

use social::SocialBackend;

#[test]
fn a_program_without_the_class_has_no_game_center() {
    assert!(apple_services::game_center().map(|s| s.id()).is_none());
}

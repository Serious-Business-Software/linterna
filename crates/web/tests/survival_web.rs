//! The zombie survival slice can be played in the browser, on the same simulation as the desktop build.

#[test]
fn survival_is_a_web_game_that_a_person_plays() {
    assert!(web::GAMES.contains(&"survival"));
    assert_eq!(web::checkpoint_tick("survival"), web::CHECKPOINT_TICK);
    assert!(web::attended(&["/day_ticks=14400".into()]));
}

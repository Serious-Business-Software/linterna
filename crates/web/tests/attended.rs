//! A game someone plays waits while the canvas is unfocused; a bot match to watch runs regardless.

fn sets(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_game_with_a_human_player_is_attended() {
    assert!(web::attended(&sets(&[])));
    assert!(web::attended(&sets(&["/p2=\"bot\""])));
    assert!(web::attended(&sets(&["/p1=\"bot\""])));
    assert!(web::attended(&sets(&["/bot=false"])));
    assert!(web::attended(&sets(&["/bot=true", "/bot=false"])));
}

#[test]
fn a_bot_match_is_unattended() {
    assert!(!web::attended(&sets(&["/bot=true"])));
    assert!(!web::attended(&sets(&["/p1=\"bot\"", "/p2=\"bot\""])));
    assert!(!web::attended(&sets(&["/bot=false", "/bot=true"])));
}

#[test]
fn an_attended_game_runs_only_while_focused() {
    assert!(web::runs(true, true));
    assert!(!web::runs(true, false));
    assert!(web::runs(false, false));
    assert!(web::runs(false, true));
}

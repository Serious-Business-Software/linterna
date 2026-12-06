use app::game_runner::title_text;

#[test]
fn the_title_shows_scores_when_the_state_has_them() {
    assert_eq!(
        title_text("pong", &serde_json::json!({"scores": [3, 5]})),
        "pong  3 : 5"
    );
    assert_eq!(title_text("pong", &serde_json::json!({"x": 1})), "pong");
    assert_eq!(
        title_text("pong", &serde_json::json!({"scores": [1]})),
        "pong"
    );
}

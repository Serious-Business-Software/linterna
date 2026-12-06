use app::game_cmd::{Common, load_config};

#[test]
fn a_value_containing_an_equals_sign_is_split_at_the_first_one() {
    let common = Common {
        sets: vec!["/p2=\"a=b\"".into()],
        ..Common::default()
    };
    let e = load_config::<pong::Pong>(include_str!("../../pong/pong.json"), &common)
        .unwrap_err()
        .to_string();
    // The pointer is /p2 and the value is the JSON string "a=b", which is not a controller: a config error, not
    // a missing-equals or missing-pointer error.
    assert!(
        e.contains("/p2") && e.contains("a=b") || e.contains("unknown variant"),
        "{e}"
    );
    assert!(!e.contains("expected <json-pointer>"), "{e}");
    assert!(!e.contains("no such field"), "{e}");
}

#[test]
fn the_default_seed_is_one_like_the_command_line() {
    assert_eq!(Common::default().seed, 1);
}

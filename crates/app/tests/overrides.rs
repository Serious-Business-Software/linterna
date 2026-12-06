use app::game_cmd::{Common, load_config};
use app::overrides::{OverrideError, apply_overrides};
use serde_json::json;

fn sets(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_set_replaces_the_value_at_the_pointer() {
    let mut c = json!({"p2": "human", "inner": {"n": 1}});
    apply_overrides(&mut c, &sets(&["/p2=\"bot\"", "/inner/n=5"])).unwrap();
    assert_eq!(c, json!({"p2": "bot", "inner": {"n": 5}}));
}

#[test]
fn bad_items_give_errors_that_name_the_pointer_and_the_reason() {
    let mut c = json!({"p2": "human"});
    let e = apply_overrides(&mut c, &sets(&["/nope=1"])).unwrap_err();
    assert_eq!(
        e,
        OverrideError::MissingPointer {
            pointer: "/nope".into()
        }
    );
    assert!(e.to_string().contains("/nope"));
    let e = apply_overrides(&mut c, &sets(&["/p2"])).unwrap_err();
    assert!(matches!(e, OverrideError::NoEquals { .. }), "{e}");
    let e = apply_overrides(&mut c, &sets(&["/p2=bot"])).unwrap_err();
    assert!(
        matches!(&e, OverrideError::BadJson { pointer, .. } if pointer == "/p2"),
        "{e}"
    );
    let e = apply_overrides(&mut c, &sets(&["=1"])).unwrap_err();
    assert!(matches!(e, OverrideError::MissingPointer { .. }), "{e}");
    assert_eq!(c, json!({"p2": "human"}), "a failed item changes nothing");
}

fn pong_config(items: &[&str]) -> anyhow::Result<serde_json::Value> {
    let common = Common {
        sets: sets(items),
        seed: 1,
        ..Common::default()
    };
    load_config::<pong::Pong>(include_str!("../../pong/pong.json"), &common)
}

#[test]
fn a_wrong_type_is_reported_against_the_field() {
    let e = pong_config(&["/win_score=\"x\""]).unwrap_err().to_string();
    assert!(e.contains("win_score"), "{e}");
    assert!(
        e.contains("expected u32"),
        "serde's expectation is kept: {e}"
    );
    let e = pong_config(&["/p2=\"robot\""]).unwrap_err().to_string();
    assert!(e.contains("/p2"), "{e}");
}

#[test]
fn good_overrides_reach_the_config() {
    let c = pong_config(&["/p1=\"bot\"", "/win_score=3"]).unwrap();
    assert_eq!(c["p1"], "bot");
    assert_eq!(c["win_score"], 3);
}

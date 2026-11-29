use sim::{Scenario, load_scenario, scenario_schema};

const MINIMAL: &str = include_str!("data/minimal.json");

fn with(f: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut v: serde_json::Value = serde_json::from_str(MINIMAL).unwrap();
    f(&mut v);
    v.to_string()
}

fn err_path(json: &str) -> String {
    match load_scenario(json).and_then(|s| s.validate().map(|_| s)) {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.path,
    }
}

#[test]
fn minimal_loads_and_validates() {
    let s: Scenario = load_scenario(MINIMAL).unwrap();
    let r = s.validate().unwrap();
    assert_eq!(r.capacity, 8);
    assert_eq!(r.enemy.max_speed.0, 2 << 16);
}

#[test]
fn bad_decimals_name_their_field() {
    assert_eq!(
        err_path(&with(|v| v["enemy"]["max_speed"] = "99999.5".into())),
        "enemy.max_speed"
    );
    assert_eq!(
        err_path(&with(|v| v["enemy"]["max_speed"] = "1e3".into())),
        "enemy.max_speed"
    );
}

#[test]
fn unknown_field_is_a_root_error() {
    assert_eq!(err_path(&with(|v| v["bogus"] = 1.into())), "$");
    assert_eq!(err_path("not json"), "$");
}

#[test]
fn range_errors_name_their_field() {
    assert_eq!(
        err_path(&with(|v| v["enemy"]["max_neighbors"] = 0.into())),
        "enemy.max_neighbors"
    );
    assert_eq!(err_path(&with(|v| v["capacity"] = 0.into())), "capacity");
    assert_eq!(
        err_path(&with(
            |v| v["arena"]["size_chunks"] = serde_json::json!([65, 1])
        )),
        "arena.size_chunks"
    );
    assert_eq!(
        err_path(&with(|v| v["script"] = serde_json::json!([]))),
        "script"
    );
    assert_eq!(
        err_path(&with(|v| v["script"][0]["move"] = serde_json::json!([2, 0]))),
        "script[0].move"
    );
    assert_eq!(
        err_path(&with(
            |v| v["player"]["start"] = serde_json::json!(["2000.0", "1.0"])
        )),
        "player.start"
    );
}

#[test]
fn script_repeats() {
    let s = load_scenario(MINIMAL).unwrap();
    assert_eq!(s.input_at(0), [1, 0]);
    assert_eq!(s.input_at(49), [1, 0]);
    assert_eq!(s.input_at(50), [0, 1]);
    assert_eq!(s.input_at(100), [1, 0]);
}

#[test]
fn schema_lists_properties() {
    assert!(scenario_schema()["properties"].get("enemy").is_some());
}

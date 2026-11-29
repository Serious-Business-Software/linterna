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

#[test]
fn player_speed_is_bounded() {
    for bad in ["0", "-1.0", "64.5", "99999.5"] {
        assert_eq!(
            err_path(&with(|v| v["player"]["speed"] = bad.into())),
            "player.speed",
            "{bad}"
        );
    }
    let ok = with(|v| v["player"]["speed"] = "64.0".into());
    assert!(load_scenario(&ok).unwrap().validate().is_ok());
}

#[test]
fn tick_zero_golden_values_are_pinned() {
    let r = load_scenario(MINIMAL).unwrap().validate().unwrap();
    let w = sim::spawn_world(&r);
    assert_eq!(w.hash().to_hex(), "a421fabda41579a9");
    let raw = |i: usize| {
        let p = w.horde.pos(i);
        (p.chunk, [p.local[0].0, p.local[1].0])
    };
    assert_eq!(raw(0), ([0, 0], [25714798, 25150170]));
    assert_eq!(raw(1), ([0, 0], [15675375, 56390827]));
}

#[test]
fn uniform_spawn_covers_the_arena_evenly() {
    let mut v: serde_json::Value = serde_json::from_str(MINIMAL).unwrap();
    v["arena"]["size_chunks"] = serde_json::json!([2, 2]);
    v["capacity"] = 20_000.into();
    let r = load_scenario(&v.to_string()).unwrap().validate().unwrap();
    let w = sim::spawn_world(&r);
    let mut buckets = [[0u32; 16]; 2];
    for i in 0..r.capacity as usize {
        let p = w.horde.pos(i);
        for (a, counts) in buckets.iter_mut().enumerate() {
            // 2 chunks span 2 << 26 raw units; 16 buckets are 1 << 23 raw units wide.
            let raw = ((p.chunk[a] - r.arena.origin_chunk[a]) as u32) << 26 | p.local[a].0 as u32;
            counts[(raw >> 23) as usize] += 1;
        }
    }
    let expected = 20_000 / 16;
    for axis in buckets {
        for n in axis {
            assert!(
                n >= expected * 8 / 10 && n <= expected * 12 / 10,
                "{n} vs {expected}"
            );
        }
    }
}

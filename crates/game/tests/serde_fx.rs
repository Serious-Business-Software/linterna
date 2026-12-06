//! Fixed-point fields serialize as raw integers and round-trip exactly (F-75).

use fixed::{Fx, Vec2Fx};

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Body {
    #[serde(with = "game::serde_fx")]
    speed: Fx,
    #[serde(with = "game::serde_fx::vec2")]
    velocity: Vec2Fx,
    #[serde(with = "game::serde_fx::option")]
    limit: Option<Fx>,
}

#[test]
fn fixed_point_fields_round_trip_as_raw_integers() {
    let body = Body {
        speed: Fx::parse("1.5").unwrap(),
        velocity: Vec2Fx::new(Fx(-1), Fx(i32::MAX)),
        limit: Some(Fx::ONE),
    };
    let json = serde_json::to_value(&body).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"speed": 98304, "velocity": [-1, 2147483647], "limit": 65536})
    );
    let back: Body = serde_json::from_value(json).unwrap();
    assert_eq!(back, body);

    let none: Body =
        serde_json::from_str(r#"{"speed": 0, "velocity": [0, 0], "limit": null}"#).unwrap();
    assert_eq!(none.limit, None);
}

#[test]
fn a_non_integer_value_is_refused() {
    let bad = serde_json::from_str::<Body>(r#"{"speed": 1.5, "velocity": [0, 0], "limit": null}"#);
    assert!(bad.is_err());
}

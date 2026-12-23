use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::{QuatFxSchema, Vec3FxSchema, WorldPos3Schema};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Body {
    #[serde(with = "game::serde_pos3")]
    pos: WorldPos3,
    #[serde(with = "game::serde_vec3")]
    vel: Vec3Fx,
    #[serde(with = "game::serde_quat")]
    rot: QuatFx,
}

#[test]
fn positions_vectors_and_quaternions_round_trip_exactly() {
    let body = Body {
        pos: WorldPos3 {
            chunk: [-3, 0, 7],
            local: [Fx::ONE, Fx::ZERO, Fx(5)],
        },
        vel: Vec3Fx::new(Fx(-1), Fx(i32::MAX), Fx(i32::MIN)),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(37)),
    };
    let text = serde_json::to_string(&body).unwrap();
    assert_eq!(serde_json::from_str::<Body>(&text).unwrap(), body);

    let val = serde_json::to_value(&body).unwrap();
    assert_eq!(
        val["pos"],
        serde_json::json!({ "chunk": [-3, 0, 7], "local": [65536, 0, 5] })
    );
    assert_eq!(val["vel"], serde_json::json!([-1, i32::MAX, i32::MIN]));
    assert_eq!(val["rot"], serde_json::json!(body.rot.components_q30()));

    for bad_quat in [
        serde_json::json!([0, 0, 0, 0]),
        serde_json::json!([0, 0, 0, -(1 << 30)]),
        serde_json::json!([0, 0, 0, 1 << 29]),
    ] {
        let mut bad = val.clone();
        bad["rot"] = bad_quat;
        assert!(serde_json::from_value::<Body>(bad).is_err());
    }
}

#[test]
fn serde_pos3_rebases_out_of_range_locals_on_deserialize() {
    let raw = serde_json::json!({
        "pos": { "chunk": [1, 2, -1], "local": [67108864, -65536, 131072] },
        "vel": [0, 0, 0],
        "rot": [0, 0, 0, 1 << 30],
    });
    let body: Body = serde_json::from_value(raw).unwrap();
    assert_eq!(
        body.pos,
        WorldPos3 {
            chunk: [2, 1, -1],
            local: [Fx::ZERO, Fx::from_int(1023), Fx::from_int(2)],
        }
    );
}

#[test]
fn schemas_match_3d_wire_shapes() {
    let pos_schema = serde_json::to_value(schemars::schema_for!(WorldPos3Schema)).unwrap();
    assert_eq!(pos_schema["type"], "object");
    assert_eq!(pos_schema["properties"]["chunk"]["type"], "array");
    assert_eq!(pos_schema["properties"]["chunk"]["minItems"], 3);
    assert_eq!(pos_schema["properties"]["local"]["type"], "array");
    assert_eq!(pos_schema["properties"]["local"]["maxItems"], 3);

    let vec_schema = serde_json::to_value(schemars::schema_for!(Vec3FxSchema)).unwrap();
    assert_eq!(vec_schema["type"], "array");
    assert_eq!(vec_schema["minItems"], 3);
    assert_eq!(vec_schema["maxItems"], 3);

    let quat_schema = serde_json::to_value(schemars::schema_for!(QuatFxSchema)).unwrap();
    assert_eq!(quat_schema["type"], "array");
    assert_eq!(quat_schema["minItems"], 4);
    assert_eq!(quat_schema["maxItems"], 4);
}

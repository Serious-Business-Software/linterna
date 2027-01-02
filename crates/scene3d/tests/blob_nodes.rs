use content::ContentSet;
use fixed::{Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::d3::{DrawItem3d, DrawList3d, SpatialWorld3d};
use game::{Color, Rgba, StateHasher};
use scene3d::{Scene3d, Scene3dDoc, Scene3dError, Transform3d};
use serde_json::{Value, json};

fn level() -> Value {
    json!({
        "nodes": {
            "plinth": { "pos": [3, 0, 0], "rot_deg": [0, 90, 0], "scale": [2, 2, 2] },
            "sculpture": {
                "parent": "plinth",
                "pos": [0, 1, 0],
                "material": { "base_color": [30, 90, 120, 255] },
                "payload": {
                    "kind": "Blob",
                    "blend": "0.25",
                    "parts": [
                        { "from": [0, 0, 0], "radius": "0.5" },
                        { "from": [1, 0, 0], "to": [1, 1, 0], "radius": "0.25" }
                    ]
                }
            }
        }
    })
}

fn load(level: &Value) -> Result<Scene3d, Scene3dError> {
    let doc = Scene3dDoc::from_json_str(&level.to_string()).expect("parse blob level");
    Scene3d::from_doc(&doc, ContentSet::empty_ref())
}

#[test]
fn a_blob_node_emits_its_parented_balls_and_capsules() {
    let scene = load(&level()).expect("load a blob level");
    let mut list = DrawList3d::new();
    scene.draw(&mut list);
    let [
        (
            id,
            _,
            DrawItem3d::Blob {
                pose,
                blob,
                material,
                cells,
                cast_shadows,
                ..
            },
        ),
    ] = list.items()
    else {
        panic!("expected one blob draw item");
    };
    assert_eq!(*id, scene.node_by_name("sculpture").unwrap().0);
    assert_eq!(
        pose.pos,
        WorldPos3::from_units(Fx::from_int(3), Fx::from_int(2), Fx::ZERO)
    );
    assert_eq!(
        pose.rot,
        QuatFx::from_yaw_pitch_roll(Angle::QUARTER_TURN, Angle::ZERO, Angle::ZERO)
    );
    assert_eq!(blob.blend(), Fx::ratio(1, 2));
    assert_eq!(blob.parts().len(), 2);
    assert_eq!(blob.parts()[0].from, Vec3Fx::ZERO);
    assert_eq!(blob.parts()[0].to, Vec3Fx::ZERO);
    assert_eq!(blob.parts()[0].radius, Fx::ONE);
    assert_eq!(
        blob.parts()[1].from,
        Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO)
    );
    assert_eq!(
        blob.parts()[1].to,
        Vec3Fx::new(Fx::from_int(2), Fx::from_int(2), Fx::ZERO)
    );
    assert_eq!(blob.parts()[1].radius, Fx::ratio(1, 2));
    assert_eq!(
        material.base_color,
        Color::Rgba(Rgba::new(30, 90, 120, 255))
    );
    assert_eq!(*cells, 32);
    assert!(*cast_shadows);
    let mut spatial = SpatialWorld3d::new();
    scene.describe_spatial(&mut spatial);
    assert!(spatial.bodies.is_empty());
}

#[test]
fn invalid_blob_settings_are_reported_at_load_time() {
    let part = json!({"from": [0, 0, 0], "radius": 1});
    for (field, value) in [
        ("parts", json!([])),
        ("parts", json!(vec![part; 33])),
        ("parts", json!([{"from": [0, 0, 0], "radius": 0}])),
        ("blend", json!("-0.5")),
        ("cells", json!(49)),
    ] {
        let mut doc = level();
        doc["nodes"]["sculpture"]["payload"][field] = value;
        let error = load(&doc).unwrap_err().to_string();
        assert!(
            error.contains("sculpture") && error.contains(field),
            "{error}"
        );
    }
}

#[test]
fn nonuniform_world_scale_is_rejected_when_loading_a_blob() {
    let mut doc = level();
    doc["nodes"]["plinth"]["scale"] = json!([2, 1, 2]);
    let error = load(&doc).unwrap_err().to_string();
    assert!(
        error.contains("sculpture") && error.contains("uniform"),
        "{error}"
    );
}

#[test]
fn an_unsupported_runtime_scale_does_not_draw_a_misshapen_blob() {
    let mut scene = load(&level()).unwrap();
    let parent = scene.node_by_name("plinth").unwrap();
    scene
        .set_transform(
            parent,
            Transform3d {
                scale: Vec3Fx::new(Fx::from_int(2), Fx::ONE, Fx::ONE),
                ..Transform3d::IDENTITY
            },
        )
        .unwrap();
    let mut list = DrawList3d::new();
    scene.draw(&mut list);
    assert!(list.items().is_empty());
    scene.set_transform(parent, Transform3d::IDENTITY).unwrap();
    scene.draw(&mut list);
    assert_eq!(list.items().len(), 1);
}

fn hash(level: &Value) -> StateHash {
    let scene = load(level).unwrap();
    let mut hasher = StateHasher::new();
    scene.hash_into(&mut hasher);
    hasher.finish()
}

#[test]
fn blob_shape_and_draw_settings_affect_the_scene_hash() {
    let base = level();
    let unchanged = hash(&base);
    let mut changed = base.clone();
    changed["nodes"]["sculpture"]["payload"]["parts"][0]["radius"] = json!(1);
    assert_ne!(hash(&changed), unchanged);
    let mut changed = base.clone();
    changed["nodes"]["sculpture"]["payload"]["cells"] = json!(24);
    assert_ne!(hash(&changed), unchanged);
    let mut changed = base.clone();
    changed["nodes"]["sculpture"]["payload"]["cast_shadows"] = json!(false);
    assert_ne!(hash(&changed), unchanged);
    changed["nodes"]["sculpture"]["payload"]["cells"] = json!(24);
    let scene = load(&changed).unwrap();
    let mut list = DrawList3d::new();
    scene.draw(&mut list);
    assert!(matches!(
        list.items()[0].2,
        DrawItem3d::Blob {
            cast_shadows: false,
            cells: 24,
            ..
        }
    ));
}

#[test]
fn a_blob_must_fit_fixed_point_after_scaling() {
    for (field, value) in [
        ("parts", json!([{"from": [16384, 0, 0], "radius": 1}])),
        ("parts", json!([{"from": [0, 0, 0], "radius": 16384}])),
        (
            "parts",
            json!([{"from": [-10000, 0, 0], "to": [10000, 0, 0], "radius": 1}]),
        ),
        ("blend", json!(16384)),
    ] {
        let mut doc = level();
        doc["nodes"]["sculpture"]["payload"][field] = value;
        let error = load(&doc).unwrap_err().to_string();
        assert!(
            error.contains("sculpture") && error.contains("fixed-point"),
            "{error}"
        );
    }
    let mut doc = level();
    doc["nodes"]["plinth"]["scale"] = json!([256, 256, 256]);
    doc["nodes"]["sculpture"]["scale"] = json!([256, 256, 256]);
    assert!(load(&doc).unwrap_err().to_string().contains("scale"));
}

#[test]
fn a_runtime_transform_must_keep_blob_geometry_in_fixed_point_range() {
    let mut doc = level();
    doc["nodes"]["plinth"]["scale"] = json!([1, 1, 1]);
    doc["nodes"]["sculpture"]["payload"]["parts"][0]["from"] = json!([16384, 0, 0]);
    let mut scene = load(&doc).unwrap();
    let parent = scene.node_by_name("plinth").unwrap();
    scene
        .set_transform(
            parent,
            Transform3d {
                scale: Vec3Fx::splat(Fx::from_int(2)),
                ..Transform3d::IDENTITY
            },
        )
        .unwrap();
    let mut list = DrawList3d::new();
    scene.draw(&mut list);
    assert!(list.items().is_empty());
}

#[test]
fn the_scene_schema_advertises_blob_part_and_cell_limits() {
    let schema = serde_json::to_value(schemars::schema_for!(Scene3dDoc)).unwrap();
    let blob = schema["$defs"]["NodePayload"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|variant| variant["properties"]["kind"]["const"] == "Blob")
        .expect("blob schema");
    assert_eq!(blob["properties"]["parts"]["minItems"], 1);
    assert_eq!(blob["properties"]["parts"]["maxItems"], 32);
    assert_eq!(blob["properties"]["cells"]["minimum"], 4);
    assert_eq!(blob["properties"]["cells"]["maximum"], 48);
}

#[test]
fn blob_bounds_must_fit_after_expanding_for_radius_and_blend() {
    for (radius, blend) in [(json!(64), json!(0)), (json!("0.25"), json!(4))] {
        let mut doc = level();
        doc["nodes"]["plinth"]["scale"] = json!([1, 1, 1]);
        doc["nodes"]["sculpture"]["payload"]["parts"][0] =
            json!({"from": [32767, 0, 0], "radius": radius});
        doc["nodes"]["sculpture"]["payload"]["blend"] = blend;
        let error = load(&doc).unwrap_err().to_string();
        assert!(
            error.contains("sculpture") && error.contains("bounds"),
            "{error}"
        );
    }
}

#[test]
fn an_explicit_capsule_endpoint_contributes_to_the_metadata_hash() {
    let base = level();
    let mut changed = base.clone();
    changed["nodes"]["sculpture"]["payload"]["parts"][0]["to"] = json!([0, 0, 0]);
    assert_ne!(hash(&changed), hash(&base));
}

#[test]
fn rotated_blob_bounds_must_fit_fixed_point() {
    let mut doc = level();
    doc["nodes"]["plinth"]["scale"] = json!([1, 1, 1]);
    doc["nodes"]["plinth"]["rot_deg"] = json!([0, 0, 45]);
    doc["nodes"]["sculpture"]["payload"]["parts"][0] =
        json!({"from": [24000, 24000, 0], "radius": 1});
    let error = load(&doc).unwrap_err().to_string();
    assert!(
        error.contains("sculpture") && error.contains("rotated bounds"),
        "{error}"
    );
}

#[test]
fn a_runtime_rotation_must_keep_blob_bounds_in_fixed_point_range() {
    let mut doc = level();
    doc["nodes"]["plinth"]["scale"] = json!([1, 1, 1]);
    doc["nodes"]["plinth"]["rot_deg"] = json!([0, 0, 0]);
    doc["nodes"]["sculpture"]["payload"]["parts"][0] =
        json!({"from": [24000, 24000, 0], "radius": 1});
    let mut scene = load(&doc).unwrap();
    let parent = scene.node_by_name("plinth").unwrap();
    scene
        .set_transform(
            parent,
            Transform3d {
                rot: QuatFx::from_yaw_pitch_roll(Angle::ZERO, Angle::ZERO, Angle::from_degrees(45)),
                ..Transform3d::IDENTITY
            },
        )
        .unwrap();
    let mut list = DrawList3d::new();
    scene.draw(&mut list);
    assert!(list.items().is_empty());
}

use content::{ContentSet, Limits, Pack};
use fixed::{Fx, Vec3Fx};
use scene3d::format::{DecimalFx, Scene3dDoc};
use scene3d::{Scene3d, Scene3dError};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn scene3d_json_rejects_cycles_duplicates_and_out_of_range_decimals() {
    let dup = r#"{
        "nodes": {
            "crate_a": { "pos": ["0", "0", "0"] },
            "crate_a": { "pos": ["1", "0", "0"] }
        }
    }"#;
    assert!(Scene3dDoc::from_json_str(dup).is_err());

    let slash = r#"{ "nodes": { "bad/name": { "pos": ["0", "0", "0"] } } }"#;
    assert!(Scene3dDoc::from_json_str(slash).is_err());

    let tilde = r#"{ "nodes": { "bad~name": { "pos": ["0", "0", "0"] } } }"#;
    assert!(Scene3dDoc::from_json_str(tilde).is_err());

    let huge = r#"{ "nodes": { "crate_a": { "pos": ["40000.0", "0", "0"] } } }"#;
    assert!(Scene3dDoc::from_json_str(huge).is_err());

    let bad_quat = r#"{ "nodes": { "crate_a": { "quat_q30": [1, 2, 3, 4] } } }"#;
    let doc_q = Scene3dDoc::from_json_str(bad_quat).expect("json syntax ok");
    assert!(Scene3d::from_doc(&doc_q, ContentSet::empty_ref()).is_err());

    let cycle = r#"{
        "nodes": {
            "a": { "parent": "b" },
            "b": { "parent": "a" }
        }
    }"#;
    let doc_c = Scene3dDoc::from_json_str(cycle).expect("valid doc");
    let err = Scene3d::from_doc(&doc_c, ContentSet::empty_ref()).unwrap_err();
    assert!(matches!(
        err,
        Scene3dError::Cycle { .. } | Scene3dError::Format(_)
    ));
}

#[test]
fn apply_overrides_moves_node_and_preserves_exact_decimals() {
    let raw = r#"{
        "nodes": {
            "crate_a": {
                "pos": ["1.5", "1.0", "-2.25"],
                "rot_deg": ["0", "90", "0"],
                "scale": ["1", "1", "1"],
                "payload": { "kind": "Primitive", "shape": "Box" },
                "collider": "Static"
            }
        }
    }"#;
    let mut doc = Scene3dDoc::from_json_str(raw).expect("parse doc");
    let mut overrides = BTreeMap::new();
    overrides.insert("/nodes/crate_a/pos/1".to_string(), json!("4.25"));
    doc.apply_overrides(&overrides).expect("apply override");

    let scene = Scene3d::from_doc(&doc, ContentSet::empty_ref()).expect("build scene");
    let id = scene.node_by_name("crate_a").expect("crate_a id");
    let (pos, _, _) = scene.world_pose(id).expect("world pose");
    assert_eq!(pos.local[0], Fx::from_decimal("1.5").unwrap());
    assert_eq!(pos.local[1], Fx::from_decimal("4.25").unwrap());
    assert_eq!(
        scene.origin.delta_to(pos),
        Vec3Fx::new(
            Fx::from_decimal("1.5").unwrap(),
            Fx::from_decimal("4.25").unwrap(),
            Fx::from_decimal("-2.25").unwrap(),
        )
    );
}

fn make_content(files: Vec<(String, Vec<u8>)>) -> ContentSet {
    let manifest = br#"{"format":1,"id":"props","version":"0.1.0","game":"demo","title":"Props"}"#;
    let pack = Pack::from_files("props", manifest, files, &Limits::DEFAULT).expect("pack");
    ContentSet::new("demo", vec![pack], &Limits::DEFAULT).expect("content set")
}

#[test]
fn nested_prefab_ref_instantiates_with_local_overrides_and_rejects_cycles() {
    let outer = r#"{
        "nodes": {
            "pod": {
                "pos": ["2.0", "1.0", "0"],
                "payload": {
                    "kind": "PrefabRef",
                    "path": "prefabs/inner.scene3d.json",
                    "overrides": {
                        "/nodes/beacon/pos/1": "3.5"
                    }
                }
            }
        }
    }"#;
    let inner = r#"{
        "nodes": {
            "beacon": {
                "pos": ["0.5", "1.0", "-1.0"],
                "payload": { "kind": "Landmark" }
            }
        }
    }"#;
    let set = make_content(vec![
        (
            "prefabs/outer.scene3d.json".into(),
            outer.as_bytes().to_vec(),
        ),
        (
            "prefabs/inner.scene3d.json".into(),
            inner.as_bytes().to_vec(),
        ),
    ]);
    let root_json = r#"{
        "nodes": {
            "bay": {
                "pos": ["10", "0", "0"],
                "payload": {
                    "kind": "PrefabRef",
                    "path": "prefabs/outer.scene3d.json"
                }
            }
        }
    }"#;
    let doc = Scene3dDoc::from_json_str(root_json).expect("root doc");
    let scene = Scene3d::from_doc(&doc, &set).expect("build nested prefab scene");
    let beacon_id = scene
        .node_by_name("bay.pod.beacon")
        .expect("prefab child instantiated under bay.pod");
    let (pos, _, _) = scene.world_pose(beacon_id).expect("world pose");
    let rel = scene.origin.delta_to(pos);
    assert_eq!(rel.x, Fx::from_decimal("12.5").unwrap());
    assert_eq!(rel.y, Fx::from_decimal("4.5").unwrap());
    assert_eq!(rel.z, Fx::from_decimal("-1.0").unwrap());

    let cyc_a = r#"{"nodes":{"x":{"payload":{"kind":"PrefabRef","path":"a.scene3d.json"}}}}"#;
    let cyc_set = make_content(vec![("a.scene3d.json".into(), cyc_a.as_bytes().to_vec())]);
    let cyc_doc = Scene3dDoc::from_json_str(cyc_a).unwrap();
    assert!(Scene3d::from_doc(&cyc_doc, &cyc_set).is_err());
}

#[test]
fn scene3d_doc_schema_and_decimal_round_trip() {
    let schema = schemars::schema_for!(Scene3dDoc);
    let schema_json = serde_json::to_value(&schema).expect("serialize schema");
    assert!(
        schema_json
            .get("properties")
            .and_then(|p| p.get("nodes"))
            .is_some()
    );

    let raw = r#"{
        "nodes": {
            "sun": {
                "pos": ["0", "12.5", "0"],
                "payload": {
                    "kind": "Light",
                    "light": { "kind": "Directional" },
                    "color": [255, 240, 220, 255],
                    "intensity": "2.5",
                    "shadows": true
                }
            }
        }
    }"#;
    let doc = Scene3dDoc::from_json_str(raw).expect("parse");
    let encoded = serde_json::to_string(&doc).expect("encode");
    let decoded = Scene3dDoc::from_json_str(&encoded).expect("round-trip decode");
    assert_eq!(doc, decoded);
    assert_eq!(
        DecimalFx(Fx::from_decimal("-3.125").unwrap()).0,
        Fx::from_decimal("-3.125").unwrap()
    );
}

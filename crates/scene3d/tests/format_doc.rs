use fixed::Fx;
use scene3d::format::{DecimalFx, NodePayload, PrimitiveKind, Scene3dDoc};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn doc_rejects_duplicate_keys_slashes_and_out_of_range_decimals() {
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

    let unknown = r#"{ "nodes": {}, "extra_field": 1 }"#;
    assert!(Scene3dDoc::from_json_str(unknown).is_err());
}

#[test]
fn apply_overrides_and_schema_round_trip_preserve_exact_decimals() {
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
    assert_eq!(
        doc.nodes["crate_a"].pos[1],
        DecimalFx(Fx::from_decimal("4.25").unwrap())
    );
    assert!(matches!(
        doc.nodes["crate_a"].payload,
        Some(NodePayload::Primitive {
            shape: PrimitiveKind::Box,
            ..
        })
    ));

    let schema = schemars::schema_for!(Scene3dDoc);
    let schema_json = serde_json::to_value(&schema).expect("serialize schema");
    assert!(
        schema_json
            .get("properties")
            .and_then(|p| p.get("nodes"))
            .is_some()
    );

    let encoded = serde_json::to_string(&doc).expect("encode");
    let decoded = Scene3dDoc::from_json_str(&encoded).expect("round-trip");
    assert_eq!(doc, decoded);
}

use content::ContentSet;
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{DrawItem3d, DrawList3d, Pose3d, SplatCloud3dId, SplatPack};
use game::{Color, Rgba, StateHasher};
use scene3d::{Scene3d, Scene3dDoc};
use serde_json::{Value, json};

fn level(payload: Value) -> String {
    json!({ "nodes": { "statue": { "payload": payload } } }).to_string()
}

#[test]
fn a_level_accepts_and_round_trips_a_splat_cloud_node() {
    let source = level(json!({
        "kind": "SplatCloud",
        "id": "statue-scan",
        "tint": [30, 60, 90, 180],
        "cast_shadows": true,
    }));
    let doc = Scene3dDoc::from_json_str(&source).unwrap();
    let again = Scene3dDoc::from_json_str(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!(doc, again);

    let typo = level(json!({"kind": "SplatCloud", "id": "statue-scan", "shadows": true}));
    assert!(Scene3dDoc::from_json_str(&typo).is_err());
}

fn scene_hash(payload: Value) -> fixed::StateHash {
    let doc = Scene3dDoc::from_json_str(&level(payload)).unwrap();
    let scene = Scene3d::from_doc(&doc, ContentSet::empty_ref()).unwrap();
    let mut hash = StateHasher::new();
    scene.hash_into(&mut hash);
    hash.finish()
}

#[test]
fn splat_asset_and_draw_settings_contribute_to_the_scene_hash() {
    let baseline = json!({"kind":"SplatCloud", "id":"statue-scan"});
    let hash = scene_hash(baseline.clone());
    assert_eq!(scene_hash(baseline.clone()), hash);
    for (key, value) in [
        ("id", json!("garden-scan")),
        ("tint", json!([255, 255, 255, 128])),
        ("cast_shadows", json!(true)),
    ] {
        let mut changed = baseline.clone();
        changed[key] = value;
        assert_ne!(scene_hash(changed), hash, "{key}");
    }
}

#[test]
fn resolved_splats_append_as_draw_items_with_world_poses_and_defaults() {
    static PACK: SplatPack = SplatPack {
        blobs: &[&[]],
        bounds: &[[[0; 3]; 2]],
    };
    let cloud = SplatCloud3dId {
        pack: &PACK,
        index: 0,
    };
    let doc = Scene3dDoc::from_json_str(
        r#"{
            "nodes": {
                "root": { "pos": [4, 1, 8], "scale": [2, 3, 1] },
                "statue": {
                    "parent": "root", "pos": [1, 2, -1],
                    "payload": {
                        "kind": "SplatCloud", "id": "scan", "tint": [30, 60, 90, 180],
                        "cast_shadows": true
                    }
                },
                "plain": {
                    "rot_deg": [0, 45, 0], "payload": { "kind": "SplatCloud", "id": "scan" }
                },
                "unresolved": { "payload": { "kind": "SplatCloud", "id": "missing" } },
                "floor": { "payload": { "kind": "Primitive", "shape": "Box" } }
            }
        }"#,
    )
    .unwrap();
    let scene = Scene3d::from_doc(&doc, ContentSet::empty_ref()).unwrap();
    let mut out = DrawList3d::new();
    scene.draw(&mut out);
    assert_eq!(out.items().len(), 1);

    scene.draw_splats(&mut out, |name| match name {
        "scan" => Some(cloud),
        "missing" => None,
        _ => panic!("unexpected splat lookup {name}"),
    });

    assert_eq!(out.items().len(), 3);
    assert!(matches!(out.items()[0].2, DrawItem3d::Primitive { .. }));
    let item = |name| {
        let id = scene.node_by_name(name).unwrap().0;
        &out.items()
            .iter()
            .find(|(draw_id, _, _)| *draw_id == id)
            .unwrap()
            .2
    };
    let units = Fx::from_int;
    assert_eq!(
        item("statue"),
        &DrawItem3d::SplatCloud {
            pose: Pose3d {
                pos: WorldPos3::from_units(units(6), units(7), units(7)),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(units(2), units(3), Fx::ONE),
            cloud,
            tint: Color::Rgba(Rgba::new(30, 60, 90, 180)),
            cast_shadows: true,
        },
    );
    let (pos, rot, scale) = scene
        .world_pose(scene.node_by_name("plain").unwrap())
        .unwrap();
    assert_ne!(rot, QuatFx::IDENTITY);
    assert_eq!(
        item("plain"),
        &DrawItem3d::SplatCloud {
            pose: Pose3d { pos, rot },
            scale,
            cloud,
            tint: Color::White,
            cast_shadows: false,
        },
    );
}

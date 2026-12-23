use content::ContentSet;
use fixed::{Fx, Vec3Fx};
use game::d3::{
    ColliderRole3d, DrawItem3d, DrawList3d, Light3dKind, SpatialShape3d, SpatialWorld3d,
};
use scene3d::Scene3d;
use scene3d::format::Scene3dDoc;

#[test]
fn scene3d_emit_draws_primitives_lights_cameras_and_colliders_deterministically() {
    let raw = r#"{
        "nodes": {
            "sun": {
                "rot_deg": ["-45", "30", "0"],
                "payload": {
                    "kind": "Light",
                    "light": { "kind": "Directional" },
                    "color": [255, 240, 210, 255],
                    "intensity": "2.0",
                    "shadows": true
                }
            },
            "crate_a": {
                "pos": ["2", "1", "-3"],
                "scale": ["2", "2", "2"],
                "payload": { "kind": "Primitive", "shape": "Box" },
                "material": { "base_color": [200, 120, 80, 255], "roughness": 160 },
                "collider": "Dynamic"
            },
            "cam_main": {
                "pos": ["0", "6", "10"],
                "rot_deg": ["-20", "0", "0"],
                "payload": { "kind": "CameraBookmark", "fov_deg": "55" }
            },
            "hero_spawn": {
                "pos": ["-2", "0", "1"],
                "payload": { "kind": "Landmark" }
            }
        }
    }"#;
    let doc = Scene3dDoc::from_json_str(raw).expect("parse doc");
    let scene = Scene3d::from_doc(&doc, ContentSet::empty_ref()).expect("load scene");

    let mut dl1 = DrawList3d::new();
    let mut dl2 = DrawList3d::new();
    scene.draw(&mut dl1);
    scene.draw(&mut dl2);
    assert_eq!(dl1.items(), dl2.items());
    assert_eq!(dl1.items().len(), 2);
    assert!(
        dl1.items()
            .iter()
            .any(|(_, _, item)| matches!(item, DrawItem3d::Primitive { .. }))
    );
    assert!(dl1.items().iter().any(|(_, _, item)| matches!(
        item,
        DrawItem3d::Light {
            kind: Light3dKind::Directional { .. },
            shadows: true,
            ..
        }
    )));

    let cams = scene.camera_bookmarks();
    assert_eq!(cams.len(), 1);
    assert_eq!(cams[0].0, "cam_main");

    let crate_id = scene.node_by_name("crate_a").expect("crate_a id");
    let mut sw = SpatialWorld3d::new();
    scene.describe_spatial(&mut sw);
    assert_eq!(sw.landmarks.len(), 1);
    assert_eq!(sw.landmarks[0].name, "hero_spawn");
    assert_eq!(sw.bodies.len(), 1);
    assert_eq!(sw.bodies[0].draw_id, crate_id.0);
    assert_eq!(sw.bodies[0].role, ColliderRole3d::Dynamic);
    match sw.bodies[0].shape {
        SpatialShape3d::Aabb(aabb) => {
            assert_eq!(
                aabb.min,
                Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::from_int(-4))
            );
            assert_eq!(
                aabb.max,
                Vec3Fx::new(Fx::from_int(3), Fx::from_int(2), Fx::from_int(-2))
            );
        }
        other => panic!("expected Aabb collider, got {other:?}"),
    }
}

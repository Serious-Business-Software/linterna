//! The Spine reader's skins and attachments (skeletal animation contract, rules 3 and 31; test 27's Spine skins and
//! test 28's attachment cases): regions, points and bounding boxes import to the committed `.skel.json`, image
//! names come from `path`, then `name`, then the key, and unsupported attachments are refused or ignored by name.

use devtools::skel_import::spine::import;
use fixed::{Fx, Vec2Fx};
use serde_json::{Value, json};
use skel::{Attachment, MeshVertices, SkeletonData};

const SKINS: &str = include_str!("data/spine/skins.json");
const SKINS_SKEL: &str = include_str!("data/spine/skins.skel.json");
const U: i32 = 65536;

fn data() -> SkeletonData {
    let imported = import(SKINS, "skins", "2", &[]).expect("imports");
    assert_eq!(imported.json, SKINS_SKEL.trim_end());
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

fn attachment<'a>(data: &'a SkeletonData, skin: usize, slot: &str, name: &str) -> &'a Attachment {
    let slot = data.slot(slot).expect("a slot").index() as u16;
    &data.skins[skin].attachments[&(slot, name.to_string())]
}

#[test]
fn skins_import_to_their_skel_json() {
    let data = data();
    assert_eq!(
        data.skins
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["default", "armor"]
    );
    let Attachment::Region {
        sprite,
        local,
        half,
        color,
        ..
    } = attachment(&data, 0, "body", "body")
    else {
        panic!("a region");
    };
    assert_eq!(sprite.name, "body");
    assert_eq!(
        (local.x.raw(), local.y.raw(), local.scale_x.raw()),
        (29 * U + U / 2, -U, 3 * U / 2)
    );
    assert_eq!(
        *half,
        Vec2Fx::new(Fx(24 * U), Fx(33 * U)),
        "half of the size times the scale"
    );
    assert_eq!(color.a, 192);
    let name = |skin, slot, key| match attachment(&data, skin, slot, key) {
        Attachment::Region { sprite, .. } => sprite.name.clone(),
        other => panic!("not a region: {other:?}"),
    };
    assert_eq!(name(0, "sword", "sword"), "weapons/sword");
    assert_eq!(name(0, "sword", "dagger"), "weapons/dagger");
    assert_eq!(name(1, "body", "body"), "body_armor");
    assert_eq!(
        attachment(&data, 0, "muzzle", "tip"),
        &Attachment::Point {
            x: Fx(36 * U + U / 2),
            y: Fx(U),
            rotation: Fx(12 * U)
        }
    );
    let Attachment::BoundingBox {
        vertices: MeshVertices::Plain(points),
    } = attachment(&data, 0, "hitbox", "box")
    else {
        panic!("a plain bounding box");
    };
    assert_eq!(points[3], Vec2Fx::new(Fx(81 * U), Fx(24 * U)));
}

type Edit = Box<dyn Fn(&mut Value)>;

fn edited(edit: &Edit) -> String {
    let mut v: Value = serde_json::from_str(SKINS).expect("json");
    edit(&mut v);
    v.to_string()
}

#[test]
fn unsupported_attachments_are_refused_or_ignored() {
    let add = |slot: &'static str, key: &'static str, a: Value| -> Edit {
        Box::new(move |v| v["skins"][0]["attachments"][slot][key] = a.clone())
    };
    let cases: Vec<(&str, Edit)> = vec![
        (
            "clipping",
            add(
                "body",
                "clip",
                json!({"type": "clipping", "end": "sword", "vertexCount": 3, "vertices": [0, 0, 1, 0, 0, 1]}),
            ),
        ),
        (
            "linked meshes",
            add(
                "body",
                "linked",
                json!({"type": "linkedmesh", "parent": "body", "width": 2, "height": 2}),
            ),
        ),
        (
            "path attachments",
            add(
                "body",
                "curve",
                json!({"type": "path", "vertexCount": 3, "vertices": [0, 0, 1, 0, 2, 0], "lengths": [2]}),
            ),
        ),
        (
            "sequences",
            add(
                "sword",
                "anim",
                json!({"width": 2, "height": 2, "sequence": {"count": 3}}),
            ),
        ),
        (
            "skin bones",
            Box::new(|v| v["skins"][1]["bones"] = json!(["hand"])),
        ),
        (
            "skin constraints",
            Box::new(|v| v["skins"][1]["ik"] = json!(["reach"])),
        ),
    ];
    for (feature, edit) in &cases {
        let e = import(&edited(edit), "skins", "2", &[])
            .expect_err(feature)
            .to_string();
        assert!(e.contains(feature), "{feature}: {e}");
        let ignored = import(&edited(edit), "skins", "2", &[feature.to_string()]).expect(feature);
        assert_eq!(ignored.warnings.len(), 1, "{feature}");
    }
    let mesh = add(
        "body",
        "skin",
        json!({"type": "mesh", "uvs": [], "triangles": [], "vertices": [], "hull": 0}),
    );
    assert!(
        import(&edited(&mesh), "skins", "2", &[]).is_err(),
        "meshes come with SK-14b"
    );
    let e = import(
        &edited(&add("body", "odd", json!({"type": "hologram"}))),
        "skins",
        "2",
        &[],
    )
    .expect_err("unknown");
    assert!(e.to_string().contains("hologram"), "{e}");
    let wrong = add(
        "hitbox",
        "box",
        json!({"type": "boundingbox", "vertexCount": 4, "vertices": [0, 0, 1]}),
    );
    assert!(import(&edited(&wrong), "skins", "2", &[]).is_err());
    let slot: Edit = Box::new(|v| v["skins"][0]["attachments"]["nowhere"] = json!({}));
    assert!(
        import(&edited(&slot), "skins", "2", &[])
            .expect_err("slot")
            .to_string()
            .contains("nowhere")
    );
}

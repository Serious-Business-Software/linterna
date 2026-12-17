//! The Spine reader's meshes (skeletal animation contract, rules 3 and 31; test 27's weight residue): plain and
//! weighted meshes and weighted bounding boxes import to the committed `.skel.json`, uvs take the 65535 scale, and
//! weights whose rounded values do not sum to one get the residue on the largest, ties to the lowest bone index.

use devtools::skel_import::spine::import;
use fixed::{Fx, Vec2Fx};
use serde_json::{Value, json};
use skel::{Attachment, MeshVertices, SkeletonData};

const MESH: &str = include_str!("data/spine/mesh.json");
const MESH_SKEL: &str = include_str!("data/spine/mesh.skel.json");

fn data() -> SkeletonData {
    let imported = import(MESH, "mesh", "1", &[]).expect("imports");
    assert_eq!(imported.json, MESH_SKEL.trim_end());
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

fn attachment<'a>(data: &'a SkeletonData, slot: &str, name: &str) -> &'a Attachment {
    let slot = data.slot(slot).expect("a slot").index() as u16;
    &data.skins[0].attachments[&(slot, name.to_string())]
}

fn weights(v: &[(u16, Vec2Fx, Fx)]) -> Vec<(u16, i32)> {
    v.iter().map(|(b, _, w)| (*b, w.raw())).collect()
}

#[test]
fn meshes_import_with_exact_weights() {
    let data = data();
    let Attachment::Mesh {
        sprite,
        uvs,
        triangles,
        vertices,
        hull,
        ..
    } = attachment(&data, "leg", "leg")
    else {
        panic!("a mesh");
    };
    assert_eq!(
        (sprite.name.as_str(), *hull, triangles.len()),
        ("legs/leg", 4, 3)
    );
    // 0.5 * 65535 = 32767.5, a tie, rounds to even.
    assert_eq!(uvs[2], [65535, 32768]);
    assert_eq!(uvs[4], [16384, 65535]);
    let MeshVertices::Weighted(v) = vertices else {
        panic!("weighted");
    };
    // Three equal thirds round to 21845 each; the missing unit goes to the lowest bone index, bone 1.
    assert_eq!(weights(&v[0]), [(3, 21845), (1, 21846), (2, 21845)]);
    assert_eq!(weights(&v[1]), [(2, 32768), (3, 32768)]);
    assert_eq!(weights(&v[2]), [(2, 45875), (3, 19661)]);
    // 0.50001 twice rounds to 32769 each; the two extra units come off bone 2, the lower index.
    assert_eq!(weights(&v[3]), [(3, 32769), (2, 32767)]);
    assert_eq!(weights(&v[4]), [(3, 65536)]);
    assert_eq!(v[0][0].1, Vec2Fx::new(Fx(-4 * 65536), Fx(163840)));
    for vertex in v {
        assert_eq!(vertex.iter().map(|(_, _, w)| w.raw()).sum::<i32>(), 65536);
    }
    let Attachment::Mesh {
        vertices: MeshVertices::Plain(points),
        color,
        ..
    } = attachment(&data, "patch", "patch")
    else {
        panic!("a plain mesh");
    };
    assert_eq!(points[1], Vec2Fx::new(Fx(663552), Fx(98304)));
    assert_eq!(color.g, 128);
    let Attachment::BoundingBox {
        vertices: MeshVertices::Weighted(b),
    } = attachment(&data, "hitbox", "box")
    else {
        panic!("a weighted bounding box");
    };
    assert_eq!(weights(&b[2]), [(2, 49152), (3, 16384)]);
}

fn edited(edit: impl Fn(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(MESH).expect("json");
    edit(&mut v);
    v.to_string()
}

#[test]
fn broken_meshes_are_refused() {
    let leg = |v: &mut Value| v["skins"][0]["attachments"]["leg"]["leg"].clone();
    let cases: Vec<(&str, Value)> = vec![
        ("5 bones", {
            let mut v: Value = serde_json::from_str(MESH).expect("json");
            let mut m = leg(&mut v);
            m["vertices"][0] = json!(5);
            m
        }),
        ("ends inside a vertex", {
            let mut v: Value = serde_json::from_str(MESH).expect("json");
            let mut m = leg(&mut v);
            let n = m["vertices"].as_array().expect("a list").len();
            m["vertices"]
                .as_array_mut()
                .expect("a list")
                .truncate(n - 2);
            m
        }),
        (
            "uvs",
            json!({"type": "mesh", "uvs": [0, 0, 1.5, 0, 0, 1], "triangles": [0, 1, 2], "vertices": [0, 0, 1, 0, 0, 1], "hull": 3}),
        ),
        (
            "multiple of three",
            json!({"type": "mesh", "uvs": [0, 0, 1, 0, 0, 1], "triangles": [0, 1], "vertices": [0, 0, 1, 0, 0, 1], "hull": 3}),
        ),
        (
            "expected",
            json!({"type": "mesh", "uvs": [0, 0, 1, 0, 0, 1, 1, 1], "triangles": [0, 1, 2], "vertices": [1, 1, 0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 1], "hull": 3}),
        ),
    ];
    for (problem, mesh) in cases {
        let text = edited(|v| v["skins"][0]["attachments"]["leg"]["leg"] = mesh.clone());
        let e = import(&text, "mesh", "1", &[])
            .expect_err(problem)
            .to_string();
        assert!(e.contains(problem), "{problem}: {e}");
    }
}

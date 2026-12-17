//! The DragonBones reader's meshes (skeletal animation contract, rules 3, 18 and 31; test 27's DragonBones weighted
//! mesh): a hand-written 5.5 export imports to its committed `.skel.json` byte for byte; an unweighted mesh and a
//! polygon take their display transform; a weighted mesh's vertices are carried from the slot's space into each
//! bone's by `slotPose` and the inverse of the bone's `bonePose`, mirrored to y-up; weights settle to exactly one;
//! and bad meshes are errors that say why.

use devtools::skel_import::dragonbones::import;
use fixed::{Fx, Vec2Fx};
use serde_json::{Value, json};
use skel::{Attachment, MeshVertices, SkeletonData};

const MESH: &str = include_str!("data/dragonbones/mesh_ske.json");
const MESH_SKEL: &str = include_str!("data/dragonbones/mesh.skel.json");
const ONE: i32 = 65536;

fn read(text: &str) -> SkeletonData {
    let imported = import(text, "worm", "0.5", &[], &|_| Some((8, 8))).expect("imports");
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

fn attachment(data: &SkeletonData, slot: &str) -> Attachment {
    let i = data.slots.iter().position(|s| s.name == slot).expect(slot) as u16;
    data.skins[0]
        .attachments
        .get(&(i, slot.to_string()))
        .expect(slot)
        .clone()
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

#[test]
fn the_mesh_export_imports_to_its_skel_json() {
    let imported = import(MESH, "worm", "0.5", &[], &|_| Some((8, 8))).expect("imports");
    assert_eq!(imported.json, MESH_SKEL.trim_end());
}

#[test]
fn weighted_vertices_move_into_each_bone() {
    let data = read(MESH);
    let Attachment::Mesh {
        sprite,
        uvs,
        triangles,
        vertices: MeshVertices::Weighted(w),
        ..
    } = attachment(&data, "skin")
    else {
        panic!("not a weighted mesh");
    };
    assert_eq!(sprite.name, "worm/skin");
    assert_eq!(uvs, [[0, 0], [0, 65535], [65535, 0], [65535, 65535]]);
    assert_eq!(triangles, [[0, 1, 2], [1, 3, 2]]);
    // The slot sits on `body`, so a vertex on `body` keeps its slot position, mirrored and halved: (0, -2) down is
    // (0, 1) up. On `tip`, 20 further along the bone, (20, -2) is (0, 1) from the tip.
    assert_eq!(w[0], [(1, v(0, ONE), Fx(ONE))]);
    assert_eq!(w[1], [(1, v(0, -ONE), Fx(ONE))]);
    // 0.3 and 0.6 round to 19661 and 39322; the residue goes to the larger, so they sum to one.
    assert_eq!(
        w[2],
        [
            (1, v(10 * ONE, ONE), Fx(19661)),
            (2, v(0, ONE), Fx(ONE - 19661))
        ]
    );
    assert_eq!(w[3], [(2, v(0, -ONE), Fx(ONE))]);
}

#[test]
fn plain_meshes_and_polygons_take_the_display_transform() {
    let data = read(MESH);
    let Attachment::Mesh {
        vertices: MeshVertices::Plain(p),
        uvs,
        ..
    } = attachment(&data, "flag")
    else {
        panic!("not a plain mesh");
    };
    // The display is 5 along the tip, turned 90 degrees clockwise on the y-down screen: (4, 0) lands 4 below
    // it, so (2.5, -2) in y-up units of half a pixel.
    assert_eq!(
        p,
        [v(5 * ONE / 2, 0), v(5 * ONE / 2, -2 * ONE), v(4 * ONE, 0)]
    );
    assert_eq!(uvs[2], [0, 32768]);
    let Attachment::BoundingBox {
        vertices: MeshVertices::Plain(b),
    } = attachment(&data, "hitbox")
    else {
        panic!("not a polygon");
    };
    assert_eq!(b, [v(0, 0), v(5 * ONE, 0), v(0, 5 * ONE)]);
}

fn with(edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(MESH).expect("json");
    edit(&mut v);
    v.to_string()
}

#[test]
fn bad_meshes_are_errors_that_say_why() {
    let skin = |v: &mut Value| v["armature"][0]["skin"][0]["slot"][0]["display"][0].take();
    let set = |key: &'static str, value: Value| {
        with(move |v| {
            let mut d = skin(v);
            d[key] = value;
            v["armature"][0]["skin"][0]["slot"][0]["display"][0] = d;
        })
    };
    let cases = [
        (set("vertices", json!([0, 0, 1])), "3 numbers"),
        (
            set("uvs", json!([0, 0, 0, 1, 1, 0, 1, 2])),
            "outside 0 to 1",
        ),
        (set("triangles", json!([0, 1])), "whole triangles"),
        (
            set("weights", json!([1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 2, 1])),
            "bone 0 has no bonePose",
        ),
        (
            set("weights", json!([1, 1, 1, 1, 1, 1])),
            "2 vertices, but 4 positions",
        ),
        (set("bonePose", json!([1, 0, 0, 0, 0, 0, 0])), "singular"),
        (set("slotPose", json!([1, 0, 0, 1])), "not 6"),
    ];
    for (text, why) in &cases {
        let err = import(text, "worm", "0.5", &[], &|_| Some((8, 8)))
            .expect_err(why)
            .to_string();
        assert!(err.contains(why), "{why}: {err}");
    }
    // A weighted mesh with its own transform is a named feature: its slotPose may or may not include it.
    let moved = set("transform", json!({"x": 3}));
    let err = import(&moved, "worm", "0.5", &[], &|_| Some((8, 8)))
        .expect_err("refused")
        .to_string();
    assert!(
        err.contains("unsupported: transformed weighted meshes ("),
        "{err}"
    );
    let ignore = ["transformed weighted meshes".to_string()];
    let imported = import(&moved, "worm", "0.5", &ignore, &|_| Some((8, 8))).expect("ignored");
    assert_eq!(imported.warnings.len(), 1);
}

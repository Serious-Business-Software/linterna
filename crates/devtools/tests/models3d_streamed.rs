//! Models that are packed to be loaded piece by piece, from `assets.json` to the pack.

mod support {
    pub mod ball;
    pub mod parts;
}

use assets3d::{CLUSTER_TAG, L3dView, ModelAsset3d};
use devtools::models3d_cook::{ModelPackOptions, cook_model_with_notes, cook_streamed_model};
use devtools::models3d_pack::{ModelSpec, check_models, pack_models};
use game::d3::AlphaMode3d;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use support::ball::ball;
use support::parts::{model, moving, part};

fn streamed(model: &ModelAsset3d) -> (Vec<u8>, Vec<String>) {
    cook_streamed_model(model, &ModelPackOptions::default()).unwrap()
}

#[test]
fn only_large_parts_that_keep_their_shape_get_pages() {
    let large = part(&ball(43, 0.1));
    let parts = vec![part(&ball(10, 0.1)), large.clone(), moving(large)];
    let model = model(parts, AlphaMode3d::Opaque);
    let (bytes, notes) = streamed(&model);
    assert_eq!(notes, Vec::<String>::new());
    assert!(bytes == streamed(&model).0);
    let view = L3dView::parse(&bytes).unwrap();
    view.verify_full_sha256().unwrap();
    assert!(view.chunk_entry(CLUSTER_TAG).is_none());
    let meta = view.meta().unwrap();
    let paged = view.pages(&meta).unwrap();
    assert_eq!(paged.parts.iter().map(|p| p.0).collect::<Vec<_>>(), [1]);
    for page in &paged.parts[0].1.pages {
        page.read(&bytes, paged.start, 32).unwrap();
    }
    // The other parts are as in a pack that is loaded whole.
    let (whole, _) = cook_model_with_notes(&model, &ModelPackOptions::default()).unwrap();
    let [here, there] = [&bytes, &whole].map(|b| ModelAsset3d::decode_l3d(b).unwrap());
    for i in [0, 2] {
        assert!(here.submeshes[i] == there.submeshes[i]);
    }
    let count = |m: &ModelAsset3d| m.submeshes[1].indices.len();
    assert!(count(&here) > 0 && count(&here) * 20 < count(&there));
    // What the simulation reads is the same, and what the renderer reads is not.
    let whole = *L3dView::parse(&whole).unwrap().header();
    assert_eq!(view.header().sim_sha256, whole.sim_sha256);
    assert_ne!(view.header().render_fingerprint, whole.render_fingerprint);
}

#[test]
fn a_see_through_part_and_a_small_one_are_packed_whole() {
    for (mesh, mode) in [
        (ball(43, 0.1), AlphaMode3d::Blend),
        (ball(10, 0.1), AlphaMode3d::Opaque),
    ] {
        let (bytes, _) = streamed(&model(vec![part(&mesh)], mode));
        let view = L3dView::parse(&bytes).unwrap();
        assert!(view.pages(&view.meta().unwrap()).unwrap().parts.is_empty());
    }
}

#[test]
fn a_mesh_that_cannot_be_made_simpler_is_named() {
    // Triangles that share no vertex and lie on nothing but open edges.
    let (positions, tris) = ball(43, 0.1);
    let apart = |(i, v): (usize, u32)| {
        let away = (i / 3) as f32 * 3.0;
        positions[v as usize].map(|p| p + away)
    };
    let corners = tris.iter().flatten().copied().enumerate().map(apart);
    let loose: Vec<_> = (0..tris.len() as u32)
        .map(|t| [t * 3, t * 3 + 1, t * 3 + 2])
        .collect();
    let model = model(vec![part(&(corners.collect(), loose))], AlphaMode3d::Opaque);
    let (_, notes) = streamed(&model);
    assert!(
        notes.len() == 1 && notes[0].contains("at any distance"),
        "{notes:?}"
    );
}

fn specs(json: serde_json::Value) -> BTreeMap<String, ModelSpec> {
    serde_json::from_value(json).unwrap()
}

#[test]
fn stream_does_not_go_with_whole_versions_or_edges() {
    let check = |more: serde_json::Value| {
        let mut spec = json!({"path": "art/a.glb", "stream": true});
        let more = more.as_object().unwrap().clone();
        spec.as_object_mut().unwrap().extend(more);
        check_models(&specs(json!({"a": spec})))
    };
    check(json!({})).unwrap();
    check(json!({"lods": true, "max_texture_size": 512})).unwrap();
    for wrong in [
        json!({"lods": false}),
        json!({"lods": [1.0, 0.5]}),
        json!({"keep_edges": true}),
    ] {
        let error = check(wrong).unwrap_err().to_string();
        assert!(error.contains("model a: \"stream\""), "{error}");
    }
    let options = ModelPackOptions {
        keep_edges: true,
        ..ModelPackOptions::default()
    };
    let small = model(vec![part(&ball(4, 0.0))], AlphaMode3d::Opaque);
    assert!(cook_streamed_model(&small, &options).is_err());
}

/// A flat square of `n` by `n` quads.
fn sheet(n: u32) -> Vec<u8> {
    let corners = (0..(n + 1) * (n + 1)).map(|v| [(v % (n + 1)) as f32, 0.0, (v / (n + 1)) as f32]);
    let mut bin: Vec<u8> = corners.flatten().flat_map(f32::to_le_bytes).collect();
    let places = bin.len();
    for c in 0..n * n {
        let a = c / n * (n + 1) + c % n;
        let quad = [a, a + n + 1, a + n + 2, a, a + n + 2, a + 1];
        bin.extend(quad.into_iter().flat_map(u32::to_le_bytes));
    }
    let root = json!({
        "asset": {"version": "2.0"},
        "buffers": [{"byteLength": bin.len()}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": places},
            {"buffer": 0, "byteOffset": places, "byteLength": bin.len() - places},
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": (n + 1) * (n + 1), "type": "VEC3",
             "min": [0, 0, 0], "max": [n, 0, n]},
            {"bufferView": 1, "componentType": 5125, "count": n * n * 6, "type": "SCALAR"},
        ],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "nodes": [{"mesh": 0}],
        "scenes": [{"nodes": [0]}],
        "scene": 0,
    });
    let mut text = serde_json::to_vec(&root).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = Vec::new();
    let head = [0x4654_6C67, 2, (28 + text.len() + bin.len()) as u32];
    head.iter().for_each(|w: &u32| out.extend(w.to_le_bytes()));
    for (kind, chunk) in [(0x4E4F_534Au32, text), (0x004E_4942, bin)] {
        out.extend((chunk.len() as u32).to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(chunk);
    }
    out
}

#[test]
fn a_model_asks_for_it_in_assets_json() {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("linterna_streamed_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("ground.glb"), sheet(110)).unwrap();
    std::fs::write(dir.join("tile.glb"), sheet(2)).unwrap();
    let models = specs(json!({
        "ground": {"path": "ground.glb", "stream": true},
        "tile": {"path": "tile.glb", "stream": true},
        "whole": {"path": "ground.glb"},
    }));
    let packed = pack_models(&dir, &models);
    std::fs::remove_dir_all(&dir).unwrap();
    let packed = packed.unwrap();
    let pages = |i: usize| {
        let view = L3dView::parse(&packed[i].l3d).unwrap();
        view.pages(&view.meta().unwrap()).unwrap().parts.len()
    };
    assert_eq!([0, 1, 2].map(pages), [1, 0, 0]);
    let said = |i: usize| {
        packed[i]
            .warnings
            .iter()
            .any(|w| w.contains("\"stream\" changes nothing"))
    };
    assert_eq!([0, 1, 2].map(said), [false, true, false]);
}

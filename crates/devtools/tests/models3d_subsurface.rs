//! `cargo xtask assets` carries materials that light goes into into a pack, and nothing else of the pack changes.

use assets3d::{L3dSimBundle, L3dView, SUBSURFACE_TAG};
use devtools::models3d_pack::{ModelSpec, PackedModel, pack_models};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

const THROUGH: &str = "KHR_materials_diffuse_transmission";
const VOLUME: &str = "KHR_materials_volume";

/// A triangle with this material.
fn glb(material: &Value, used: &[&str]) -> Vec<u8> {
    let corners = [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let mut bin: Vec<u8> = Vec::new();
    bin.extend(corners.iter().flatten().flat_map(|v| v.to_le_bytes()));
    bin.extend([0u16, 1, 2, 0].iter().flat_map(|v| v.to_le_bytes()));
    let root = json!({
        "asset": { "version": "2.0" },
        "extensionsUsed": used,
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 6 },
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
              "min": [0, 0, 0], "max": [1, 1, 0] },
            { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" },
        ],
        "materials": [material],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1, "material": 0 }] }],
        "nodes": [{ "mesh": 0 }],
        "scenes": [{ "nodes": [0] }],
        "scene": 0,
    });
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let total = 28 + text.len() + bin.len();
    let mut out = b"glTF".to_vec();
    for word in [2, total as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(text);
    for word in [bin.len() as u32, 0x004E_4942] {
        out.extend(word.to_le_bytes());
    }
    out.extend(bin);
    out
}

fn pack(file: &[u8]) -> PackedModel {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("linterna-subsurface-{}-{n}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("wax.glb"), file).unwrap();
    let models = BTreeMap::from([("wax".to_owned(), ModelSpec::Path("wax.glb".to_owned()))]);
    let packed = pack_models(&dir, &models);
    std::fs::remove_dir_all(&dir).unwrap();
    packed.unwrap().remove(0)
}

fn wax() -> Value {
    json!({ "extensions": {
        THROUGH: { "diffuseTransmissionFactor": 0.5 },
        VOLUME: { "thicknessFactor": 1, "attenuationDistance": 0.25, "attenuationColor": [0.5, 0.25, 0.125] },
    } })
}

#[test]
fn the_material_is_in_the_pack_and_the_rest_of_it_is_as_before() {
    let plain = pack(&glb(&json!({}), &[]));
    let with = pack(&glb(&wax(), &[THROUGH, VOLUME]));
    assert_eq!(with.warnings, plain.warnings);
    let [a, b] = [&plain, &with].map(|p| L3dView::parse(&p.l3d).unwrap());
    assert!(a.chunk_entry(SUBSURFACE_TAG).is_none());
    let found = b.subsurface().unwrap();
    assert_eq!((found.len(), found[0].material), (1, 0));
    assert_eq!(found[0].distance, 250_000);
    for tag in [*b"SIM0", *b"META", *b"VERT", *b"INDX", *b"TEXD"] {
        let [a, b] = [&a, &b].map(|v| v.chunk_bytes(tag).unwrap().into_owned());
        assert_eq!(a, b, "{tag:?}");
    }
}

#[test]
fn a_simulation_cannot_tell_the_two_packs_apart() {
    let plain = pack(&glb(&json!({}), &[]));
    let with = pack(&glb(&wax(), &[THROUGH, VOLUME]));
    let [a, b] = [&plain, &with].map(|p| L3dSimBundle::decode(&p.l3d).unwrap());
    assert_eq!(a, b);
    let prints =
        [&plain, &with].map(|p| L3dView::parse(&p.l3d).unwrap().header().render_fingerprint);
    assert_ne!(prints[0], prints[1]);
}

#[test]
fn one_extension_without_the_other_still_warns() {
    let mut glass = wax();
    glass["extensions"].as_object_mut().unwrap().remove(THROUGH);
    let packed = pack(&glb(&glass, &[VOLUME]));
    let said = "model wax: degraded extension KHR_materials_volume".to_owned();
    assert!(packed.warnings.contains(&said), "{:?}", packed.warnings);
    let view = L3dView::parse(&packed.l3d).unwrap();
    assert!(view.chunk_entry(SUBSURFACE_TAG).is_none());
}

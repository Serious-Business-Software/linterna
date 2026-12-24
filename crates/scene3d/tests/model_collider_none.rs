use assets3d::model::ModelAsset3d;
use fixed::Fx;
use game::ContentSet;
use game::d3::SpatialWorld3d;
use scene3d::{Scene3d, Scene3dDoc};

fn prop_glb() -> Vec<u8> {
    let coords: [u32; 9] = [
        0x0000_0000,
        0x0000_0000,
        0x0000_0000, //
        0x3F80_0000,
        0x0000_0000,
        0x0000_0000, //
        0x0000_0000,
        0x3F80_0000,
        0x0000_0000, //
    ];
    let mut bin = Vec::new();
    for w in coords {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    let json = format!(
        r#"{{
          "asset":{{"version":"2.0","extras":{{"renderForward":"-Z"}}}},
          "buffers":[{{"byteLength":{}}}],
          "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{}}}],
          "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}}],
          "nodes":[{{"name":"prop-col","mesh":0}}],
          "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}]
        }}"#,
        bin.len(),
        bin.len()
    );
    let mut jb = json.into_bytes();
    while !jb.len().is_multiple_of(4) {
        jb.push(b' ');
    }
    let total = 12 + 8 + jb.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&jb);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    out
}

#[test]
fn explicit_collider_none_suppresses_bound_model_colliders() {
    let (model, _) = ModelAsset3d::from_glb_bytes(&prop_glb()).expect("valid glb");
    let doc = Scene3dDoc::from_json_str(
        r#"{
  "nodes": {
    "omitted": {
      "pos": ["0", "0", "0"],
      "payload": { "kind": "Model", "id": "prop" }
    },
    "explicit_none": {
      "pos": ["5", "0", "0"],
      "payload": { "kind": "Model", "id": "prop" },
      "collider": "None"
    }
  }
}"#,
    )
    .expect("valid scene doc");
    let mut scene = Scene3d::from_doc(&doc, ContentSet::empty_ref()).expect("load scene");
    scene.bind_models(&[model]);

    let omitted_id = scene.node_by_name("omitted").unwrap();
    let none_id = scene.node_by_name("explicit_none").unwrap();
    let mut sp = SpatialWorld3d::new();
    scene.describe_spatial(&mut sp);

    assert!(sp.bodies.iter().any(|b| b.draw_id == omitted_id.0));
    assert!(!sp.bodies.iter().any(|b| b.draw_id == none_id.0));
    let omitted_bb = sp
        .bodies
        .iter()
        .find(|b| b.draw_id == omitted_id.0)
        .unwrap()
        .shape
        .bounds();
    assert_eq!(omitted_bb.max.y, Fx::ONE);
}

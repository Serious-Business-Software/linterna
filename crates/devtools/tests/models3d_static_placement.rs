fn pack_glb(json: serde_json::Value, bin: &[u8]) -> Vec<u8> {
    let mut j_pad = serde_json::to_vec(&json).expect("json");
    while !j_pad.len().is_multiple_of(4) {
        j_pad.push(b' ');
    }
    let mut b_pad = bin.to_vec();
    while !b_pad.len().is_multiple_of(4) {
        b_pad.push(0);
    }
    let total = 12 + 8 + j_pad.len() + 8 + b_pad.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(j_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&j_pad);
    out.extend_from_slice(&(b_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&b_pad);
    out
}

#[test]
fn static_instances_retain_world_placement_and_facing() {
    use assets3d::ModelAsset3d;
    use devtools::models3d_pack::{ModelSpec, pack_models};
    use std::collections::BTreeMap;
    let dir = std::env::temp_dir().join(format!("linterna-placement-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let bin: Vec<_> = [0., 0., 0., 1., 0., 0., 0., 1., 0.]
        .into_iter()
        .chain([0., 0.6, 0.8].repeat(3))
        .chain([1., 0., 0., 1.].repeat(3))
        .flat_map(f32::to_le_bytes)
        .collect();
    let glb = pack_glb(
        serde_json::json!({
           "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,2]}],
           "nodes":[{"translation":[4,0,3],"children":[1]},
                    {"translation":[0,1,0],"scale":[-2,3,1],"mesh":0},
                    {"translation":[0,5,0],"mesh":0}],
           "meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1,"TANGENT":2}}]}],
           "buffers":[{"byteLength":120}],"bufferViews":[{"buffer":0,"byteLength":120}],
           "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
            {"bufferView":0,"byteOffset":36,"componentType":5126,"count":3,"type":"VEC3"},
            {"bufferView":0,"byteOffset":72,"componentType":5126,"count":3,"type":"VEC4"}]
        }),
        &bin,
    );
    std::fs::write(dir.join("instances.glb"), &glb).unwrap();
    let spec: ModelSpec = serde_json::from_str(r#"{"path":"instances.glb"}"#).unwrap();
    let packed = pack_models(&dir, &BTreeMap::from([("instances".into(), spec)]));
    std::fs::remove_dir_all(&dir).unwrap();
    let model = ModelAsset3d::decode_l3d(&packed.unwrap()[0].l3d).unwrap();
    assert_eq!(model.submeshes.len(), 2);
    let points = |i: usize| {
        let mesh = &model.submeshes[i];
        mesh.indices
            .iter()
            .map(|&j| mesh.vertices[j as usize].pos.map(f32::from_bits))
            .collect::<Vec<_>>()
    };
    // glTF defaults to +Z forward. Linterna rotates it to -Z.
    assert_eq!(points(0), [[-4., 1., -3.], [-4., 4., -3.], [-2., 1., -3.]]);
    assert_eq!(points(1), [[0., 5., 0.], [-1., 5., 0.], [0., 6., 0.]]);
    let vertex = &model.submeshes[0].vertices[0];
    let [_, ny, nz] = vertex.normal.map(f32::from_bits);
    assert!((ny + 0.25 * nz).abs() < 0.002 && nz < -0.96);
    let [tx, _, _, hand] = vertex.tangent.map(f32::from_bits);
    assert!(tx > 0.99 && hand < 0.);
    let local = ModelAsset3d::from_glb_bytes(&glb).unwrap().0;
    assert_eq!(local.submeshes[0].vertices, local.submeshes[1].vertices);
    assert_eq!(local.sim, model.sim);
}

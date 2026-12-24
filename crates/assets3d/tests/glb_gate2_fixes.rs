use assets3d::accessor::ParsedGlb;
use assets3d::forward::decompose_node_matrix;
use assets3d::model::ModelAsset3d;
use assets3d::schema::JsonDecimal;
use assets3d::wire::{Asset3dError, parse_glb_chunks};
use fixed::{Affine3, Fx, Vec3Fx};

fn pack_glb(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut jb = json.as_bytes().to_vec();
    while !jb.len().is_multiple_of(4) {
        jb.push(b' ');
    }
    let mut bb = bin.to_vec();
    while !bb.len().is_multiple_of(4) {
        bb.push(0);
    }
    let total = 12 + 8 + jb.len() + 8 + bb.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&jb);
    out.extend_from_slice(&(bb.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bb);
    out
}

fn push_words(bin: &mut Vec<u8>, words: &[u32]) -> (usize, usize) {
    let off = bin.len();
    for &w in words {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    (off, words.len() * 4)
}

fn tri_bin() -> (Vec<u8>, usize, usize) {
    let mut bin = Vec::new();
    let (po, pl) = push_words(
        &mut bin,
        &[
            0x0000_0000,
            0x0000_0000,
            0x0000_0000, //
            0x3F80_0000,
            0x0000_0000,
            0x0000_0000, //
            0x0000_0000,
            0x3F80_0000,
            0x0000_0000, //
        ],
    );
    (bin, po, pl)
}

#[test]
fn rejects_omitted_buffer_view_oom_and_mandatory_attributes() {
    let pos_u32max = pack_glb(
        r#"{
          "asset":{"version":"2.0"},
          "nodes":[{"mesh":0}],
          "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
          "accessors":[{"componentType":5126,"count":4294967295,"type":"VEC3"}]
        }"#,
        &[],
    );
    let chunks = parse_glb_chunks(&pos_u32max).expect("valid glb container");
    assert!(ParsedGlb::from_chunks(chunks).is_err());

    let pos_no_bv = pack_glb(
        r#"{
          "asset":{"version":"2.0"},
          "nodes":[{"mesh":0}],
          "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
          "accessors":[{"componentType":5126,"count":3,"type":"VEC3"}]
        }"#,
        &[],
    );
    assert!(ModelAsset3d::from_glb_bytes(&pos_no_bv).is_err());

    let (bin, po, pl) = tri_bin();
    let idx_no_bv = pack_glb(
        &format!(
            r#"{{
              "asset":{{"version":"2.0"}},
              "buffers":[{{"byteLength":{}}}],
              "bufferViews":[{{"buffer":0,"byteOffset":{po},"byteLength":{pl}}}],
              "accessors":[
                {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"componentType":5123,"count":3,"type":"SCALAR"}}
              ],
              "nodes":[{{"mesh":0}}],
              "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}]
            }}"#,
            bin.len()
        ),
        &bin,
    );
    assert!(ModelAsset3d::from_glb_bytes(&idx_no_bv).is_err());

    let sampler_no_bv = pack_glb(
        &format!(
            r#"{{
              "asset":{{"version":"2.0"}},
              "buffers":[{{"byteLength":{}}}],
              "bufferViews":[{{"buffer":0,"byteOffset":{po},"byteLength":{pl}}}],
              "accessors":[
                {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"componentType":5126,"count":1,"type":"SCALAR"}},
                {{"bufferView":0,"componentType":5126,"count":1,"type":"VEC3"}}
              ],
              "nodes":[{{"mesh":0}}],
              "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],
              "skins":[{{"joints":[0]}}],
              "animations":[{{"samplers":[{{"input":1,"output":2}}],"channels":[{{"sampler":0,"target":{{"node":0,"path":"translation"}}}}]}}]
            }}"#,
            bin.len()
        ),
        &bin,
    );
    assert!(ModelAsset3d::from_glb_bytes(&sampler_no_bv).is_err());

    let ibm_no_bv = pack_glb(
        &format!(
            r#"{{
              "asset":{{"version":"2.0"}},
              "buffers":[{{"byteLength":{}}}],
              "bufferViews":[{{"buffer":0,"byteOffset":{po},"byteLength":{pl}}}],
              "accessors":[
                {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"componentType":5126,"count":1,"type":"MAT4"}}
              ],
              "nodes":[{{"mesh":0,"skin":0}}],
              "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],
              "skins":[{{"joints":[0],"inverseBindMatrices":1}}]
            }}"#,
            bin.len()
        ),
        &bin,
    );
    assert!(ModelAsset3d::from_glb_bytes(&ibm_no_bv).is_err());
}

#[test]
fn rejects_oob_skin_mismatched_attribute_kinds_and_non_finite_normals_or_tangents() {
    let (mut bin, po, pl) = tri_bin();
    let oob_skin = pack_glb(
        &format!(
            r#"{{
              "asset":{{"version":"2.0"}},
              "buffers":[{{"byteLength":{}}}],
              "bufferViews":[{{"buffer":0,"byteOffset":{po},"byteLength":{pl}}}],
              "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}}],
              "nodes":[{{"mesh":0,"skin":9}}],
              "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}]
            }}"#,
            bin.len()
        ),
        &bin,
    );
    assert!(matches!(
        ModelAsset3d::from_glb_bytes(&oob_skin),
        Err(Asset3dError::IndexOutOfBounds)
    ));

    let (vec2_off, vec2_len) = push_words(&mut bin, &[0; 6]);
    let bad_normal_kind = pack_glb(
        &format!(
            r#"{{
              "asset":{{"version":"2.0"}},
              "buffers":[{{"byteLength":{}}}],
              "bufferViews":[
                {{"buffer":0,"byteOffset":{po},"byteLength":{pl}}},
                {{"buffer":0,"byteOffset":{vec2_off},"byteLength":{vec2_len}}}
              ],
              "accessors":[
                {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}}
              ],
              "nodes":[{{"mesh":0}}],
              "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}}}}]}}]
            }}"#,
            bin.len()
        ),
        &bin,
    );
    assert!(ModelAsset3d::from_glb_bytes(&bad_normal_kind).is_err());

    let (vec3_off, vec3_len) = push_words(&mut bin, &[0; 9]);
    let bad_joints_kind = pack_glb(
        &format!(
            r#"{{
              "asset":{{"version":"2.0"}},
              "buffers":[{{"byteLength":{}}}],
              "bufferViews":[
                {{"buffer":0,"byteOffset":{po},"byteLength":{pl}}},
                {{"buffer":0,"byteOffset":{vec3_off},"byteLength":{vec3_len}}}
              ],
              "accessors":[
                {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"bufferView":1,"componentType":5121,"count":3,"type":"VEC3"}}
              ],
              "nodes":[{{"mesh":0}}],
              "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"JOINTS_0":1}}}}]}}]
            }}"#,
            bin.len()
        ),
        &bin,
    );
    assert!(ModelAsset3d::from_glb_bytes(&bad_joints_kind).is_err());

    let (nan_nrm_off, nan_nrm_len) = push_words(
        &mut bin,
        &[
            0x7FC0_0000,
            0x3F80_0000,
            0x0000_0000, // NaN normal
            0x0000_0000,
            0x3F80_0000,
            0x0000_0000, //
            0x0000_0000,
            0x3F80_0000,
            0x0000_0000, //
        ],
    );
    let nan_normal = pack_glb(
        &format!(
            r#"{{
              "asset":{{"version":"2.0"}},
              "buffers":[{{"byteLength":{}}}],
              "bufferViews":[
                {{"buffer":0,"byteOffset":{po},"byteLength":{pl}}},
                {{"buffer":0,"byteOffset":{nan_nrm_off},"byteLength":{nan_nrm_len}}}
              ],
              "accessors":[
                {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}}
              ],
              "nodes":[{{"mesh":0}}],
              "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}}}}]}}]
            }}"#,
            bin.len()
        ),
        &bin,
    );
    assert!(matches!(
        ModelAsset3d::from_glb_bytes(&nan_normal),
        Err(Asset3dError::NonFiniteVertex)
    ));

    let (inf_tan_off, inf_tan_len) = push_words(
        &mut bin,
        &[
            0x7F80_0000,
            0,
            0,
            0x3F80_0000, // +Inf tangent
            0x3F80_0000,
            0,
            0,
            0x3F80_0000, //
            0x3F80_0000,
            0,
            0,
            0x3F80_0000, //
        ],
    );
    let inf_tangent = pack_glb(
        &format!(
            r#"{{
              "asset":{{"version":"2.0"}},
              "buffers":[{{"byteLength":{}}}],
              "bufferViews":[
                {{"buffer":0,"byteOffset":{po},"byteLength":{pl}}},
                {{"buffer":0,"byteOffset":{inf_tan_off},"byteLength":{inf_tan_len}}}
              ],
              "accessors":[
                {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                {{"bufferView":1,"componentType":5126,"count":3,"type":"VEC4"}}
              ],
              "nodes":[{{"mesh":0}}],
              "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TANGENT":1}}}}]}}]
            }}"#,
            bin.len()
        ),
        &bin,
    );
    assert!(matches!(
        ModelAsset3d::from_glb_bytes(&inf_tangent),
        Err(Asset3dError::NonFiniteVertex)
    ));
}

#[test]
fn decompose_node_matrix_handles_negative_det_and_large_scale_without_overflow() {
    let d = |s: &str| serde_json::from_str::<JsonDecimal>(s).unwrap();
    let neg_diag = [
        d("2"),
        d("0"),
        d("0"),
        d("0"), //
        d("0"),
        d("-3"),
        d("0"),
        d("0"), //
        d("0"),
        d("0"),
        d("4"),
        d("0"), //
        d("0"),
        d("0"),
        d("0"),
        d("1"), //
    ];
    let (t, r, s) = decompose_node_matrix(&neg_diag).expect("decompose diag(2,-3,4)");
    let xf = Affine3::from_trs(t, r, s);
    let out = xf.apply(Vec3Fx::ONE);
    assert_eq!(
        out,
        Vec3Fx::new(Fx::from_int(2), Fx::from_int(-3), Fx::from_int(4))
    );

    let huge = [
        d("1000000000"),
        d("0"),
        d("0"),
        d("0"), //
        d("0"),
        d("1000000000"),
        d("0"),
        d("0"), //
        d("0"),
        d("0"),
        d("1000000000"),
        d("0"), //
        d("0"),
        d("0"),
        d("0"),
        d("1"), //
    ];
    assert!(decompose_node_matrix(&huge).is_err());
}

#[test]
fn skips_non_triangle_primitives_consistently_with_sim_groups() {
    let (bin, po, pl) = tri_bin();
    let glb = pack_glb(
        &format!(
            r#"{{
              "asset":{{"version":"2.0"}},
              "buffers":[{{"byteLength":{}}}],
              "bufferViews":[{{"buffer":0,"byteOffset":{po},"byteLength":{pl}}}],
              "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}}],
              "nodes":[{{"mesh":0}}],
              "meshes":[{{"primitives":[
                {{"mode":1,"attributes":{{"POSITION":0}}}},
                {{"mode":4,"attributes":{{"POSITION":0}}}}
              ]}}]
            }}"#,
            bin.len()
        ),
        &bin,
    );
    let (model, _) = ModelAsset3d::from_glb_bytes(&glb).expect("mixed primitive modes");
    assert_eq!(model.submeshes.len(), 1);
    assert_eq!(model.sim.submesh_groups.len(), 1);
}

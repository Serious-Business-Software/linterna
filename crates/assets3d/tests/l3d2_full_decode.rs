//! `ModelAsset3d::decode_l3d` returns the geometry, morphs and textures of an `L3D2` pack, not only its names, and the
//! texture chunk may be larger than the others.

use assets3d::extract::ModelSimData;
use assets3d::*;
use fixed::{Aabb3, Vec3Fx};

fn words(v: [f32; 3]) -> [u32; 3] {
    v.map(f32::to_bits)
}

fn close(a: [u32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|i| (f32::from_bits(a[i]) - b[i]).abs() < 1e-4)
}

fn tex(format: TexFormat, mip_kind: MipKind, byte_offset: u32, byte_len: u32) -> L3d2TexDesc {
    L3d2TexDesc {
        width: 4,
        height: 4,
        format,
        mip_kind,
        mips: vec![L3d2MipSlice {
            byte_offset,
            byte_len,
            width: 4,
            height: 4,
        }],
    }
}

fn input() -> L3d2CookedInput {
    let h = (0.5f32.sqrt() * 32767.0).round() as i16;
    // The second vertex is turned a quarter about X (+Z normal to -Y) and mirrored; the rest are unturned.
    let turns = [[0, 0, 0, 32767], [-h, 0, 0, -h], [0, 0, 0, 32767]];
    let mut vertex_bytes = Vec::new();
    for (i, qtangent) in turns.into_iter().enumerate() {
        vertex_bytes.extend_from_slice(bytemuck::bytes_of(&L3dSkinnedUv1Vertex {
            pos: words([i as f32, 2.5, -1.0]),
            qtangent,
            color: [10, 20, 30, 40 + i as u8],
            uv0: [0.25f32.to_bits(), 0.5f32.to_bits()],
            uv1: [0.75f32.to_bits(), 1.0f32.to_bits()],
            joints: [1, 2, 3, 4],
            weights: [40000, 25535, 0, 0],
        }));
    }
    let index_bytes = [0u16, 1, 2, 2, 1, 0]
        .iter()
        .flat_map(|i| i.to_le_bytes())
        .collect();
    let lod = |index_offset, min| LodRange3d {
        index_offset,
        index_count: 3,
        max_screen_error_px: 0,
        min_distance_fx: fixed::Fx::from_int(min),
    };
    // A 4x4 BC1 block of pure red, then eight-bit channels.
    let mut tex_bytes = vec![0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0];
    tex_bytes.extend([255u8, 128].repeat(16));
    tex_bytes.extend([77u8; 16]);
    L3d2CookedInput {
        profile: L3d2Profile::DesktopBc,
        render_fingerprint: [2; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [1; 32],
            sim: ModelSimData {
                authored_forward: AuthoredForward::NegZ,
                bounds: Aabb3 {
                    min: Vec3Fx::ZERO,
                    max: Vec3Fx::ONE,
                },
                sockets: vec![],
                equipment_sets: vec![],
                submesh_groups: vec![0],
                colliders: vec![],
            },
            skins: vec![],
            clips: vec![],
            morph_count: 1,
            default_morph_weights: vec![],
        },
        meta: L3d2Meta {
            submeshes: vec![L3d2SubmeshMeta {
                name: "tri".into(),
                part_order: None,
                group: 0,
                material: None,
                skin: None,
                bone_palette: vec![],
                vertex_format: VertexFormatId::SkinnedUv1_52,
                vertex_offset: 0,
                vertex_count: 3,
                index_width: IndexWidth::U16,
                index_byte_offset: 0,
                lods: vec![lod(0, 0), lod(3, 9)],
                morph_names: vec!["smile".into()],
                default_morph_weights: vec![],
            }],
            materials: vec![],
            textures: vec![
                tex(TexFormat::Bc1Srgb, MipKind::Color, 0, 8),
                tex(TexFormat::Rg8, MipKind::Normal, 8, 32),
                tex(TexFormat::R8, MipKind::Linear, 40, 16),
            ],
        },
        vertex_bytes,
        index_bytes,
        morphs: vec![vec![SparseMorphTarget {
            name: "smile".into(),
            pos_scale: words([0.5, 0.1, 0.0]),
            nrm_scale: [0; 3],
            tan_scale: [0; 3],
            entries: vec![SparseMorphDelta {
                vertex_index: 2,
                dpos: [-3, 7, 0],
                dnrm: None,
                dtan: None,
            }],
        }]],
        tex_bytes,
        debug_edges: None,
        geometry_codec: ChunkCodec::Deflate,
        tex_codec: ChunkCodec::Raw,
    }
}

#[test]
fn decode_l3d_returns_l3d2_geometry_and_morphs() {
    let blob = encode_l3d2(&input()).unwrap();
    let model = ModelAsset3d::decode_l3d(&blob).unwrap();
    let sm = &model.submeshes[0];
    assert_eq!(sm.indices, [0, 1, 2], "only the full-detail triangles");
    assert_eq!(sm.vertices.len(), 3);
    let v = sm.vertices[1];
    assert_eq!(v.pos, words([1.0, 2.5, -1.0]));
    assert_eq!(v.uv0, [0.25f32.to_bits(), 0.5f32.to_bits()]);
    assert_eq!(v.uv1, [0.75f32.to_bits(), 1.0f32.to_bits()]);
    assert_eq!(v.color_rgba8.to_le_bytes(), [10, 20, 30, 41]);
    assert_eq!(v.joints_u8x4.to_le_bytes(), [1, 2, 3, 4]);
    assert_eq!(v.weights_unorm16x4, [40000 | (25535 << 16), 0]);
    assert!(
        close(v.normal, [0.0, -1.0, 0.0]),
        "{:?}",
        v.normal.map(f32::from_bits)
    );
    assert!(close(
        [v.tangent[0], v.tangent[1], v.tangent[2]],
        [1.0, 0.0, 0.0]
    ));
    assert_eq!(f32::from_bits(v.tangent[3]), -1.0);
    assert!(close(sm.vertices[0].normal, [0.0, 0.0, 1.0]));

    let mt = &sm.morph_targets[0];
    assert_eq!(mt.pos_deltas[0], [0; 3]);
    assert_eq!(mt.pos_deltas[2], words([-3.0 * 0.5, 7.0 * 0.1, 0.0]));
    assert!(mt.normal_deltas.is_empty() && mt.tangent_deltas.is_empty());
}

#[test]
fn decode_l3d_returns_l3d2_textures_as_rgba() {
    let blob = encode_l3d2(&input()).unwrap();
    let model = ModelAsset3d::decode_l3d(&blob).unwrap();
    let first = |i: usize| {
        let t = &model.textures[i];
        assert_eq!((t.width, t.height, t.rgba.len()), (4, 4, 64));
        [t.rgba[0], t.rgba[1], t.rgba[2], t.rgba[3]]
    };
    assert_eq!(first(0), [255, 0, 0, 255], "block-compressed colour");
    let n = first(1);
    assert_eq!((n[0], n[1], n[3]), (255, 128, 255));
    assert!(n[2].abs_diff(128) <= 1, "z comes from x and y: {n:?}");
    assert_eq!(first(2), [77, 77, 77, 255], "one channel spreads to grey");
}

#[test]
fn a_bad_index_or_texture_length_is_an_error() {
    let mut bad = input();
    bad.index_bytes[0] = 9;
    assert!(ModelAsset3d::decode_l3d(&encode_l3d2(&bad).unwrap()).is_err());
    let mut bad = input();
    bad.meta.textures[0].mips[0].byte_len = 4;
    assert!(ModelAsset3d::decode_l3d(&encode_l3d2(&bad).unwrap()).is_err());
}

#[test]
fn only_the_texture_chunk_may_pass_64_mib() {
    let raw = vec![0u8; MAX_RAW_CHUNK_BYTES + 16];
    let write = |tag| {
        let spec = L3d2ChunkSpec {
            tag,
            codec: ChunkCodec::Deflate,
            align_log2: 4,
            flags: 0,
            raw: &raw,
        };
        write_l3d2_container(&L3d2Header::default(), &[spec])
    };
    let blob = write(*b"TEXD").expect("a large texture chunk packs");
    let view = L3dView::parse(&blob).expect("and parses");
    assert_eq!(view.chunk_bytes(*b"TEXD").unwrap().len(), raw.len());
    assert!(write(*b"VERT").is_err());
}

#[test]
fn morph_deltas_round_as_a_float_multiplication_does() {
    let scales = [
        0x3E4C_CCCD,
        0x0000_0007,
        0x0080_0001,
        0x7F7F_FFFF,
        0x7F00_0000,
        0xBF12_3457,
    ];
    let deltas = [1i16, -1, 3, 7, 1000, -12345, 32767, -32767, 21845];
    for (scale, delta) in scales.iter().flat_map(|s| deltas.map(|d| (*s, d))) {
        let mut case = input();
        case.morphs[0][0].pos_scale = [scale; 3];
        case.morphs[0][0].entries[0].dpos = [delta; 3];
        let model = ModelAsset3d::decode_l3d(&encode_l3d2(&case).unwrap()).unwrap();
        let want = (f32::from(delta) * f32::from_bits(scale)).to_bits();
        let got = model.submeshes[0].morph_targets[0].pos_deltas[2];
        assert_eq!(got, [want; 3], "{delta} * {scale:#x}");
    }
}

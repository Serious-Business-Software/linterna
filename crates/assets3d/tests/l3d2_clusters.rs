//! The clusters of a pack come back as they were written, old packs have none, and damaged ones are refused.

use assets3d::{
    AuthoredForward, CLUSTER_TAG, ChunkCodec, Cluster3d, ClusterGroup3d, ClusteredPart3d,
    IndexWidth, L3d2ChunkSpec, L3d2CookedInput, L3d2Meta, L3d2Profile, L3d2SubmeshMeta,
    L3dSimBundle, L3dView, LodRange3d, ModelAsset3d, ModelSimData, VertexFormatId, encode_l3d2,
    encode_l3d2_with_clusters, write_l3d2_container,
};
use fixed::{Aabb3, Fx, Vec3Fx};

fn part(name: &str, vertex_format: VertexFormatId, indices: u32) -> L3d2SubmeshMeta {
    L3d2SubmeshMeta {
        name: name.to_owned(),
        part_order: None,
        group: 0,
        material: None,
        skin: None,
        bone_palette: Vec::new(),
        vertex_format,
        vertex_offset: 0,
        vertex_count: 6,
        index_width: IndexWidth::U16,
        index_byte_offset: 0,
        lods: vec![LodRange3d {
            index_offset: 0,
            index_count: indices,
            max_screen_error_px: 0,
            min_distance_fx: Fx::ZERO,
        }],
        morph_names: Vec::new(),
        default_morph_weights: Vec::new(),
    }
}

/// Two rigid parts of twelve indices, and one with bones.
fn input() -> L3d2CookedInput {
    L3d2CookedInput {
        profile: L3d2Profile::Portable,
        render_fingerprint: [3; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [4; 32],
            sim: ModelSimData {
                authored_forward: AuthoredForward::NegZ,
                bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
                sockets: Vec::new(),
                equipment_sets: Vec::new(),
                submesh_groups: vec![0; 3],
                colliders: Vec::new(),
            },
            skins: Vec::new(),
            clips: Vec::new(),
            morph_count: 0,
            default_morph_weights: Vec::new(),
        },
        meta: L3d2Meta {
            submeshes: vec![
                part("a", VertexFormatId::Static32, 12),
                part("b", VertexFormatId::StaticUv1_40, 12),
                part("c", VertexFormatId::Skinned44, 12),
            ],
            materials: Vec::new(),
            textures: Vec::new(),
        },
        vertex_bytes: vec![0; 6 * 44],
        index_bytes: [0u8, 0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0].repeat(2),
        morphs: Vec::new(),
        tex_bytes: Vec::new(),
        debug_edges: None,
        geometry_codec: ChunkCodec::Deflate,
        tex_codec: ChunkCodec::Raw,
    }
}

fn cluster(made_by: Option<u32>, used_by: Option<u32>, first: u32, count: u32) -> Cluster3d {
    Cluster3d {
        made_by,
        used_by,
        first,
        count,
    }
}

/// Two clusters, made into one, made into one more.
fn clusters() -> ClusteredPart3d {
    ClusteredPart3d {
        groups: [0.0f32, 0.5]
            .map(|e| ClusterGroup3d { error: e.to_bits() })
            .to_vec(),
        clusters: vec![
            cluster(None, Some(0), 0, 6),
            cluster(None, Some(0), 6, 6),
            cluster(Some(0), Some(1), 12, 6),
            cluster(Some(1), None, 18, 3),
        ],
        simpler: vec![0, 1, 2, 3, 4, 5, 0, 2, 5],
    }
}

#[test]
fn clusters_come_back_as_they_were() {
    let input = input();
    for parts in [
        vec![(0, clusters())],
        vec![(0, clusters()), (1, clusters())],
    ] {
        let bytes = encode_l3d2_with_clusters(&input, &parts).unwrap();
        assert!(bytes == encode_l3d2_with_clusters(&input, &parts).unwrap());
        let view = L3dView::parse(&bytes).unwrap();
        view.verify_full_sha256().unwrap();
        assert_eq!(view.clusters(&view.meta().unwrap()).unwrap(), parts);
    }
}

#[test]
fn everything_else_in_the_pack_is_the_same() {
    let input = input();
    let [plain, with] = [
        encode_l3d2(&input).unwrap(),
        encode_l3d2_with_clusters(&input, &[(0, clusters())]).unwrap(),
    ];
    assert!(plain == encode_l3d2_with_clusters(&input, &[]).unwrap());
    let [plain, with] = [&plain, &with].map(|b| L3dView::parse(b).unwrap());
    assert!(plain.clusters(&input.meta).unwrap().is_empty());
    assert!(plain.chunk_entry(CLUSTER_TAG).is_none());
    assert_eq!(plain.header().sim_sha256, with.header().sim_sha256);
    for tag in [*b"SIM0", *b"META", *b"VERT", *b"INDX"] {
        assert!(plain.chunk_bytes(tag).unwrap() == with.chunk_bytes(tag).unwrap());
    }
}

#[test]
fn a_reader_of_whole_models_gets_the_full_mesh() {
    let input = input();
    let model = |parts: &[(u32, ClusteredPart3d)]| {
        ModelAsset3d::decode_l3d(&encode_l3d2_with_clusters(&input, parts).unwrap()).unwrap()
    };
    assert_eq!(model(&[(0, clusters())]).submeshes, model(&[]).submeshes);
}

/// A change that no pack may have.
type Damage = fn(&mut ClusteredPart3d);

#[test]
fn wrong_clusters_are_never_written() {
    let wrong: [(&str, Damage); 14] = [
        ("an error that is not a number", |p| {
            p.groups[1].error = f32::NAN.to_bits()
        }),
        ("an endless error", |p| {
            p.groups[1].error = f32::INFINITY.to_bits()
        }),
        ("an error below 0", |p| {
            p.groups[0].error = (-1.0f32).to_bits()
        }),
        ("errors that fall", |p| p.groups.swap(0, 1)),
        ("a group that makes itself", |p| {
            p.clusters[2].used_by = Some(0)
        }),
        ("a group that makes an earlier one", |p| {
            (p.clusters[2].made_by, p.clusters[2].used_by) = (Some(1), Some(0));
        }),
        ("a group that is not there", |p| {
            p.clusters[2].used_by = Some(2)
        }),
        ("a group that makes nothing", |p| {
            p.clusters[3].made_by = Some(0)
        }),
        ("a gap", |p| p.clusters[1].first = 9),
        ("part of a triangle", |p| {
            (
                p.clusters[0].count,
                p.clusters[1].first,
                p.clusters[1].count,
            ) = (5, 5, 7);
        }),
        ("a cluster of nothing", |p| p.clusters[3].count = 0),
        ("a triangle of the full mesh missing", |p| {
            p.clusters[1].made_by = Some(0)
        }),
        ("a triangle too many", |p| p.simpler.push(0)),
        ("a vertex that is not there", |p| p.simpler[4] = 6),
    ];
    for (what, damage) in wrong {
        let mut part = clusters();
        damage(&mut part);
        let written = encode_l3d2_with_clusters(&input(), &[(0, part)]);
        assert!(written.is_err(), "{what} was written");
    }
    for parts in [
        vec![(3, clusters())],
        vec![(2, clusters())],
        vec![(1, clusters()), (0, clusters())],
        vec![(0, clusters()), (0, clusters())],
    ] {
        let numbers: Vec<u32> = parts.iter().map(|p| p.0).collect();
        assert!(
            encode_l3d2_with_clusters(&input(), &parts).is_err(),
            "{numbers:?}"
        );
    }
    // Whole versions would stand where the simpler clusters are.
    let mut both = input();
    both.meta.submeshes[0].lods = [(0, 12), (12, 3)]
        .map(|(index_offset, index_count)| LodRange3d {
            index_offset,
            index_count,
            max_screen_error_px: 0,
            min_distance_fx: Fx::from_int(index_offset as i32),
        })
        .to_vec();
    both.meta.submeshes[1].index_byte_offset = 32;
    both.index_bytes = vec![0; 32 + 24];
    assert!(encode_l3d2_with_clusters(&both, &[]).is_ok());
    assert!(encode_l3d2_with_clusters(&both, &[(0, clusters())]).is_err());
}

/// The pack with other bytes for its clusters, and checksums that fit them.
fn with_raw(raw: &[u8]) -> Vec<u8> {
    let bytes = encode_l3d2(&input()).unwrap();
    let view = L3dView::parse(&bytes).unwrap();
    let tags = [*b"SIM0", *b"META", *b"VERT", *b"INDX", *b"TEXD"];
    let kept = tags.map(|tag| (tag, view.chunk_bytes(tag).unwrap()));
    let spec = |tag, raw| L3d2ChunkSpec {
        tag,
        codec: ChunkCodec::Raw,
        align_log2: 4,
        flags: 0,
        raw,
    };
    let mut chunks: Vec<_> = kept.iter().map(|(tag, raw)| spec(*tag, &raw[..])).collect();
    chunks.push(spec(CLUSTER_TAG, raw));
    write_l3d2_container(view.header(), &chunks).unwrap()
}

#[test]
fn damaged_clusters_are_an_error_and_never_a_panic() {
    let bytes = encode_l3d2_with_clusters(&input(), &[(0, clusters()), (1, clusters())]).unwrap();
    let view = L3dView::parse(&bytes).unwrap();
    let good = view.chunk_bytes(CLUSTER_TAG).unwrap().into_owned();
    let read = |raw: &[u8]| {
        let bytes = with_raw(raw);
        let view = L3dView::parse(&bytes).unwrap();
        view.clusters(&view.meta().unwrap())
    };
    assert_eq!(read(&good).unwrap().len(), 2);
    for len in 0..good.len() {
        assert!(read(&good[..len]).is_err(), "{len} bytes of {}", good.len());
    }
    assert!(read(&[&good[..], &[0; 4]].concat()).is_err());
    let mut refused = 0;
    for at in 0..good.len() {
        for change in [1, 0x80, 0xFF] {
            let mut raw = good.clone();
            raw[at] ^= change;
            // Another vertex or a slightly larger error is still a mesh.
            refused += usize::from(read(&raw).is_err());
        }
    }
    assert!(refused > good.len() * 2, "{refused} of {}", good.len() * 3);
    // Counts far beyond the bytes that are there.
    for at in [8, 12, 16] {
        let mut raw = good.clone();
        raw[at..at + 4].fill(0xFF);
        assert!(read(&raw).is_err());
    }
}

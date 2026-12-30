//! The pages of a pack come back as they were written, are read one by one, and are refused when damaged.

use assets3d::{
    AuthoredForward, ChunkCodec, ClusterGroup3d, IndexWidth, L3d2CookedInput, L3d2Meta,
    L3d2Profile, L3d2SubmeshMeta, L3dSimBundle, L3dView, LodRange3d, ModelAsset3d, ModelSimData,
    PAGE_LIST_TAG, PAGE_VERTEX_BYTES, PAGES_TAG, Page3d, PagedCluster3d, PagedPart3d,
    VertexFormatId, crc32_ieee, encode_l3d2, encode_l3d2_with_pages,
};
use fixed::{Aabb3, Fx, Vec3Fx};
use miniz_oxide::deflate::compress_to_vec;

/// A coarse mesh of one triangle, `parts` times.
fn input(parts: usize, vertex_format: VertexFormatId) -> L3d2CookedInput {
    let part = L3d2SubmeshMeta {
        name: "ground".to_owned(),
        part_order: None,
        group: 0,
        material: None,
        skin: None,
        bone_palette: Vec::new(),
        vertex_format,
        vertex_offset: 0,
        vertex_count: 3,
        index_width: IndexWidth::U16,
        index_byte_offset: 0,
        lods: vec![LodRange3d {
            index_offset: 0,
            index_count: 3,
            max_screen_error_px: 0,
            min_distance_fx: Fx::ZERO,
        }],
        morph_names: Vec::new(),
        default_morph_weights: Vec::new(),
    };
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
                submesh_groups: vec![0; parts],
                colliders: Vec::new(),
            },
            skins: Vec::new(),
            clips: Vec::new(),
            morph_count: 0,
            default_morph_weights: Vec::new(),
        },
        meta: L3d2Meta {
            submeshes: vec![part; parts],
            materials: Vec::new(),
            textures: Vec::new(),
        },
        vertex_bytes: vec![0; 3 * 44],
        index_bytes: vec![0, 0, 1, 0, 2, 0],
        morphs: Vec::new(),
        tex_bytes: Vec::new(),
        debug_edges: None,
        geometry_codec: ChunkCodec::Deflate,
        tex_codec: ChunkCodec::Raw,
    }
}

fn cluster(made_by: Option<u32>, used_by: Option<u32>, count: u32) -> PagedCluster3d {
    PagedCluster3d {
        made_by,
        used_by,
        count,
        corners: [[-1.0f32; 3], [1.0; 3]].map(|c| c.map(f32::to_bits)),
    }
}

/// The bytes of a page with `vertices` of 32 bytes, all `fill`, and these indices.
fn page(bytes: &mut Vec<u8>, vertices: u32, fill: u8, indices: &[u16]) -> Page3d {
    let mut raw = vec![fill; vertices as usize * 32];
    raw.extend(indices.iter().flat_map(|i| i.to_le_bytes()));
    let stored = compress_to_vec(&raw, 6);
    let first = bytes.len() as u32;
    bytes.extend(&stored);
    Page3d {
        first,
        stored: stored.len() as u32,
        vertices,
        indices: indices.len() as u32,
        crc32: crc32_ieee(&stored),
    }
}

/// Four triangles, made into two, made into the coarse one. Each step has a page.
fn paged() -> (PagedPart3d, Vec<u8>) {
    let mut bytes = Vec::new();
    let pages = vec![
        page(&mut bytes, 4, 7, &[0, 1, 2, 0, 2, 3]),
        page(&mut bytes, 6, 9, &[0, 1, 2, 0, 2, 3, 3, 4, 5, 0, 4, 5]),
    ];
    let group = |error: f32, page| {
        let error = error.to_bits();
        (ClusterGroup3d { error }, page)
    };
    let part = PagedPart3d {
        groups: vec![group(0.25, 1), group(0.5, 0)],
        clusters: vec![
            cluster(Some(1), None, 3),
            cluster(Some(0), Some(1), 6),
            cluster(None, Some(0), 9),
            cluster(None, Some(0), 3),
        ],
        pages,
    };
    (part, bytes)
}

fn encode(parts: &[(u32, PagedPart3d)], bytes: &[u8]) -> Result<Vec<u8>, assets3d::Asset3dError> {
    encode_l3d2_with_pages(&input(3, VertexFormatId::Static32), parts, bytes)
}

#[test]
fn pages_come_back_as_they_were_and_are_read_one_by_one() {
    let (part, bytes) = paged();
    let parts = vec![(0, part.clone()), (2, part.clone())];
    let pack = encode(&parts, &bytes).unwrap();
    assert!(pack == encode(&parts, &bytes).unwrap());
    let view = L3dView::parse(&pack).unwrap();
    view.verify_full_sha256().unwrap();
    let paged = view.pages(&view.meta().unwrap()).unwrap();
    assert_eq!(paged.parts, parts);
    assert_eq!(pack[paged.start..][..bytes.len()], bytes);
    let mesh = part.pages[1].read(&pack, paged.start, 32).unwrap();
    assert_eq!(mesh.vertices, [9; 6 * 32]);
    assert_eq!(mesh.indices, [0, 1, 2, 0, 2, 3, 3, 4, 5, 0, 4, 5]);
}

#[test]
fn a_pack_without_pages_is_as_before_and_has_none() {
    let input = input(3, VertexFormatId::Static32);
    let plain = encode_l3d2(&input).unwrap();
    assert!(plain == encode_l3d2_with_pages(&input, &[], &[]).unwrap());
    let view = L3dView::parse(&plain).unwrap();
    assert!(view.pages(&input.meta).unwrap().parts.is_empty());
    // A reader of whole models gets the coarse mesh.
    let (part, bytes) = paged();
    let with = encode(&[(0, part)], &bytes).unwrap();
    let [plain, with] = [plain, with].map(|b| ModelAsset3d::decode_l3d(&b).unwrap());
    assert_eq!(plain.submeshes, with.submeshes);
}

/// A change that no pack may have.
type Damage = fn(&mut PagedPart3d);

#[test]
fn wrong_pages_are_never_written() {
    let wrong: [(&str, Damage); 17] = [
        ("an error that is not a number", |p| {
            p.groups[1].0.error = f32::NAN.to_bits()
        }),
        ("errors that fall", |p| {
            p.groups[0].0.error = 1.0f32.to_bits()
        }),
        ("a page that is not there", |p| p.groups[0].1 = 2),
        ("a group that is not there", |p| {
            p.clusters[1].used_by = Some(2)
        }),
        ("a group that makes itself", |p| {
            p.clusters[1].made_by = Some(1)
        }),
        ("a group that makes nothing", |p| {
            p.clusters[1].made_by = None
        }),
        ("a group that replaces nothing", |p| {
            p.groups.push((
                ClusterGroup3d {
                    error: 1.0f32.to_bits(),
                },
                0,
            ));
            p.clusters[0].made_by = Some(2);
        }),
        ("pages in no order", |p| p.clusters.swap(1, 3)),
        ("the coarse mesh behind a page", |p| p.clusters.swap(0, 1)),
        ("part of a triangle", |p| {
            (p.clusters[2].count, p.clusters[3].count) = (8, 4)
        }),
        ("a cluster of nothing", |p| p.clusters[3].count = 0),
        ("too many triangles for the page", |p| {
            p.clusters[3].count = 6
        }),
        ("a triangle without a cluster", |p| p.pages[1].indices += 3),
        ("a coarse triangle too many", |p| p.clusters[0].count = 6),
        ("a box that is not a number", |p| {
            p.clusters[3].corners[1][2] = f32::NAN.to_bits()
        }),
        ("a page outside of the bytes", |p| p.pages[1].stored += 1),
        ("a page that is too large", |p| {
            p.pages[0].vertices = PAGE_VERTEX_BYTES as u32 / 32 + 1
        }),
    ];
    let (part, bytes) = paged();
    for (what, damage) in wrong {
        let mut part = part.clone();
        damage(&mut part);
        assert!(encode(&[(0, part)], &bytes).is_err(), "{what} was written");
    }
    for numbers in [vec![3], vec![1, 0], vec![0, 0]] {
        let parts: Vec<_> = numbers.iter().map(|&n| (n, part.clone())).collect();
        assert!(encode(&parts, &bytes).is_err(), "{numbers:?}");
    }
    let bones = input(1, VertexFormatId::Skinned44);
    assert!(encode_l3d2_with_pages(&bones, &[(0, part)], &bytes).is_err());
}

#[test]
fn a_damaged_page_is_an_error_for_that_page_alone() {
    let (part, bytes) = paged();
    let good = encode(&[(0, part)], &bytes).unwrap();
    let view = L3dView::parse(&good).unwrap();
    let place = |tag| view.chunk_entry(tag).unwrap().byte_offset as usize;
    let paged = view.pages(&view.meta().unwrap()).unwrap();
    let [first, second] = paged.parts[0].1.pages[..] else {
        panic!("two pages");
    };
    for at in 0..second.stored as usize {
        let mut pack = good.clone();
        pack[paged.start + second.first as usize + at] ^= 0x10;
        let view = L3dView::parse(&pack).unwrap();
        assert!(view.verify_full_sha256().is_err());
        assert_eq!(view.pages(&view.meta().unwrap()).unwrap(), paged);
        assert!(first.read(&pack, paged.start, 32).is_ok());
        assert!(second.read(&pack, paged.start, 32).is_err(), "byte {at}");
    }
    // The list has a checksum like every other chunk.
    let mut pack = good.clone();
    pack[place(PAGE_LIST_TAG)] ^= 1;
    assert!(L3dView::parse(&pack).is_err());
    assert_eq!(place(PAGES_TAG), paged.start);
    // Numbers that no pack has are refused as well.
    let wrong = [
        Page3d {
            first: u32::MAX,
            ..second
        },
        Page3d {
            stored: u32::MAX,
            ..second
        },
        Page3d {
            vertices: u32::MAX,
            ..second
        },
        Page3d {
            indices: u32::MAX,
            ..second
        },
        Page3d {
            vertices: 5,
            ..second
        },
    ];
    for page in wrong {
        assert!(page.read(&good, paged.start, 32).is_err(), "{page:?}");
    }
    assert!(second.read(&good, usize::MAX, 32).is_err());
    assert!(second.read(&good[..paged.start], paged.start, 32).is_err());
}

#[test]
fn an_index_past_the_vertices_is_an_error() {
    let mut bytes = Vec::new();
    let page = page(&mut bytes, 3, 0, &[0, 1, 3]);
    assert!(page.read(&bytes, 0, 32).is_err());
}

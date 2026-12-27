//! `ChunkCodec::DeflateRows`: texture rows stored as differences from their neighbours, then deflated.

use assets3d::extract::ModelSimData;
use assets3d::{
    Asset3dError, AuthoredForward, ChunkCodec, L3d2ChunkSpec, L3d2CookedInput, L3d2Header,
    L3d2Meta, L3d2MipSlice, L3d2Profile, L3d2TexDesc, L3dSimBundle, L3dView, MipKind, TexFormat,
    encode_l3d2, write_l3d2_container,
};
use fixed::{Aabb3, Vec3Fx};
use proptest::prelude::*;

fn level(offset: usize, w: u16, h: u16, bytes: usize) -> L3d2MipSlice {
    L3d2MipSlice {
        byte_offset: offset as u32,
        byte_len: (usize::from(w) * usize::from(h) * bytes) as u32,
        width: w,
        height: h,
    }
}

fn texture(format: TexFormat, mips: Vec<L3d2MipSlice>) -> L3d2TexDesc {
    L3d2TexDesc {
        width: mips[0].width,
        height: mips[0].height,
        format,
        mip_kind: MipKind::Linear,
        mips,
    }
}

fn input(textures: Vec<L3d2TexDesc>, tex_bytes: Vec<u8>, tex_codec: ChunkCodec) -> L3d2CookedInput {
    L3d2CookedInput {
        profile: L3d2Profile::Portable,
        render_fingerprint: [2; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [1; 32],
            sim: ModelSimData {
                authored_forward: AuthoredForward::NegZ,
                bounds: Aabb3 {
                    min: Vec3Fx::ZERO,
                    max: Vec3Fx::ONE,
                },
                sockets: Vec::new(),
                equipment_sets: Vec::new(),
                submesh_groups: Vec::new(),
                colliders: Vec::new(),
            },
            skins: Vec::new(),
            clips: Vec::new(),
            morph_count: 0,
            default_morph_weights: Vec::new(),
        },
        meta: L3d2Meta {
            submeshes: Vec::new(),
            materials: Vec::new(),
            textures,
        },
        vertex_bytes: Vec::new(),
        index_bytes: Vec::new(),
        morphs: Vec::new(),
        tex_bytes,
        debug_edges: None,
        geometry_codec: ChunkCodec::Raw,
        tex_codec,
    }
}

fn texd(blob: &[u8]) -> Result<Vec<u8>, Asset3dError> {
    Ok(L3dView::parse(blob)?.chunk_bytes(*b"TEXD")?.into_owned())
}

proptest! {
    #[test]
    fn any_texels_read_back_exactly(
        bytes in proptest::collection::vec(any::<u8>(), 400),
        smooth in any::<bool>(),
        (w, h) in (1u16..=9, 1u16..=9),
    ) {
        let mut bytes = bytes;
        if smooth {
            for (i, b) in bytes.iter_mut().enumerate() {
                *b = (i as u8).wrapping_mul(3).wrapping_add(*b & 1);
            }
        }
        for (format, size) in [(TexFormat::Rgba8Srgb, 4), (TexFormat::Rg8, 2), (TexFormat::R8, 1)] {
            // A gap before the second level, as alignment leaves.
            let first = level(0, w, h, size);
            let second = level(first.byte_len as usize + 3, 2, 2, size);
            let len = (second.byte_offset + second.byte_len) as usize;
            let cooked = input(
                vec![texture(format, vec![first]), texture(format, vec![second])],
                bytes[..len].to_vec(),
                ChunkCodec::DeflateRows,
            );
            let blob = encode_l3d2(&cooked).expect("encode");
            prop_assert_eq!(texd(&blob).expect("read"), &bytes[..len]);
        }
    }
}

#[test]
fn a_smooth_texture_stores_far_fewer_bytes_as_rows() {
    let texels: Vec<u8> = (0..128u32 * 128)
        .flat_map(|i| {
            [
                (i % 128 + i / 128) as u8,
                (i / 128) as u8,
                (i % 128) as u8,
                255,
            ]
        })
        .collect();
    let tex = || vec![texture(TexFormat::Rgba8, vec![level(0, 128, 128, 4)])];
    let stored = |codec| {
        let blob = encode_l3d2(&input(tex(), texels.clone(), codec)).expect("encode");
        let view = L3dView::parse(&blob).expect("parse");
        let entry = view.chunk_entry(*b"TEXD").expect("textures");
        assert_eq!(entry.raw_len as usize, texels.len());
        entry.stored_len
    };
    let (plain, rows) = (stored(ChunkCodec::Deflate), stored(ChunkCodec::DeflateRows));
    assert!(rows * 4 < plain, "{plain} -> {rows}");
}

#[test]
fn rows_are_for_uncompressed_texture_levels_only() {
    let mip = L3d2MipSlice {
        byte_offset: 0,
        byte_len: 8,
        width: 4,
        height: 4,
    };
    let block = input(
        vec![texture(TexFormat::Bc4, vec![mip])],
        vec![9; 8],
        ChunkCodec::DeflateRows,
    );
    assert!(encode_l3d2(&block).is_err());

    // Levels that share bytes would be undone twice.
    let shared = vec![level(0, 4, 4, 1), level(8, 2, 2, 1)];
    let shared = input(
        vec![texture(TexFormat::R8, shared)],
        vec![9; 16],
        ChunkCodec::DeflateRows,
    );
    assert!(encode_l3d2(&shared).is_err());

    let mut geometry = input(Vec::new(), Vec::new(), ChunkCodec::Raw);
    geometry.geometry_codec = ChunkCodec::DeflateRows;
    assert!(encode_l3d2(&geometry).is_err());
}

#[test]
fn a_damaged_rows_chunk_is_an_error() {
    let cooked = input(
        vec![texture(TexFormat::R8, vec![level(0, 4, 4, 1)])],
        (0..16).collect(),
        ChunkCodec::DeflateRows,
    );
    let good = encode_l3d2(&cooked).expect("encode");
    let view = L3dView::parse(&good).expect("parse");
    let meta = view.chunk_bytes(*b"META").expect("meta").into_owned();
    // The same chunks with `stored` in place of the texture bytes, marked as rows.
    let with = |stored: &[u8]| {
        let spec = |tag, codec, raw| L3d2ChunkSpec {
            tag,
            codec,
            align_log2: 0,
            flags: 0,
            raw,
        };
        let chunks = [
            spec(*b"META", ChunkCodec::Raw, meta.as_slice()),
            spec(*b"VERT", ChunkCodec::Raw, &[]),
            spec(*b"INDX", ChunkCodec::Raw, &[]),
            spec(*b"TEXD", ChunkCodec::Deflate, stored),
        ];
        let mut blob = write_l3d2_container(&L3d2Header::default(), &chunks).expect("write");
        let entry = 128 + 3 * 32;
        blob[entry + 4] = ChunkCodec::DeflateRows as u8;
        blob[entry + 16..entry + 20].copy_from_slice(&16u32.to_le_bytes());
        blob
    };
    // One byte says how the level's rows are stored: 0 is as they are.
    let texels: Vec<u8> = (0..16).collect();
    let plain = [&[0], texels.as_slice()].concat();
    assert_eq!(texd(&with(&plain)).expect("plain rows"), texels);
    let unknown = [&[9], texels.as_slice()].concat();
    for bad in [unknown.as_slice(), &plain[..16], &[0; 18], &[]] {
        assert!(matches!(texd(&with(bad)), Err(Asset3dError::InvalidL3d(_))));
    }
}

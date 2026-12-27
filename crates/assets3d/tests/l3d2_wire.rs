use assets3d::{
    Asset3dError, ChunkCodec, IndexWidth, L3D2_HEADER_LEN, L3D2_MAGIC, L3D2_VERSION, L3d2ChunkSpec,
    L3d2Header, L3d2Profile, L3dSkinnedUv1Vertex, L3dSkinnedVertex, L3dStaticUv1Vertex,
    L3dStaticVertex, L3dView, MAX_RAW_CHUNK_BYTES, MAX_RAW_TEXTURE_BYTES, MipKind, TexFormat,
    VertexFormatId, crc32_ieee, write_l3d2_container,
};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::mem::size_of;

fn sample_header(profile: L3d2Profile) -> L3d2Header {
    L3d2Header {
        header_flags: 0,
        profile,
        chunk_count: 0,
        total_byte_len: 0,
        sim_fingerprint: [0x11; 32],
        render_fingerprint: [0x22; 32],
        sim_sha256: [0; 32],
    }
}

fn patch_u32(buf: &mut [u8], at: usize, value: u32) {
    buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn patch_u16(buf: &mut [u8], at: usize, value: u16) {
    buf[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn assert_invalid_l3d<T: std::fmt::Debug>(res: Result<T, Asset3dError>) {
    assert!(
        matches!(res, Err(Asset3dError::InvalidL3d(_))),
        "expected Err(Asset3dError::InvalidL3d(_)), got {res:?}"
    );
}

fn build_two_chunk_raw() -> Vec<u8> {
    let chunks = [
        L3d2ChunkSpec {
            tag: *b"SIM0",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: b"sim-payload-bytes-0123",
        },
        L3d2ChunkSpec {
            tag: *b"VERT",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: b"vertex-buffer-bytes-4567",
        },
    ];
    write_l3d2_container(&sample_header(L3d2Profile::Portable), &chunks).expect("encode")
}

#[test]
fn vertex_struct_sizes_and_enum_discriminants() {
    assert_eq!(size_of::<L3dStaticVertex>(), 32);
    assert_eq!(size_of::<L3dStaticUv1Vertex>(), 40);
    assert_eq!(size_of::<L3dSkinnedVertex>(), 44);
    assert_eq!(size_of::<L3dSkinnedUv1Vertex>(), 52);

    assert_eq!(bytemuck::bytes_of(&L3dStaticVertex::default()).len(), 32);
    assert_eq!(bytemuck::bytes_of(&L3dStaticUv1Vertex::default()).len(), 40);
    assert_eq!(bytemuck::bytes_of(&L3dSkinnedVertex::default()).len(), 44);
    assert_eq!(
        bytemuck::bytes_of(&L3dSkinnedUv1Vertex::default()).len(),
        52
    );

    assert_eq!(L3d2Profile::Portable as u8, 0);
    assert_eq!(L3d2Profile::DesktopBc as u8, 1);
    assert_eq!(L3d2Profile::MobileEtc2 as u8, 2);

    assert_eq!(ChunkCodec::Raw as u8, 0);
    assert_eq!(ChunkCodec::Deflate as u8, 1);

    assert_eq!(VertexFormatId::Static32 as u8, 0);
    assert_eq!(VertexFormatId::StaticUv1_40 as u8, 1);
    assert_eq!(VertexFormatId::Skinned44 as u8, 2);
    assert_eq!(VertexFormatId::SkinnedUv1_52 as u8, 3);
    assert_eq!(VertexFormatId::Static32.byte_stride(), 32);
    assert_eq!(VertexFormatId::StaticUv1_40.byte_stride(), 40);
    assert_eq!(VertexFormatId::Skinned44.byte_stride(), 44);
    assert_eq!(VertexFormatId::SkinnedUv1_52.byte_stride(), 52);

    assert_eq!(IndexWidth::U16 as u8, 0);
    assert_eq!(IndexWidth::U32 as u8, 1);

    let tex_variants = [
        TexFormat::Rgba8Srgb,
        TexFormat::Rgba8,
        TexFormat::Rg8,
        TexFormat::R8,
        TexFormat::Bc1Srgb,
        TexFormat::Bc3Srgb,
        TexFormat::Bc4,
        TexFormat::Bc5,
        TexFormat::Etc2Rgb8Srgb,
        TexFormat::Etc2Rgb8A1Srgb,
        TexFormat::Etc2Rgba8Srgb,
        TexFormat::EacR11,
        TexFormat::EacRg11,
    ];
    for (idx, fmt) in tex_variants.iter().enumerate() {
        assert_eq!(*fmt as usize, idx);
    }

    assert_eq!(MipKind::Color as u8, 0);
    assert_eq!(MipKind::CutOut as u8, 1);
    assert_eq!(MipKind::Linear as u8, 2);
    assert_eq!(MipKind::Normal as u8, 3);
}

#[test]
fn crc32_ieee_matches_standard_vectors() {
    assert_eq!(crc32_ieee(b""), 0);
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
}

#[test]
fn container_is_deterministic_aligned_and_roundtrips_raw_and_deflate() {
    let sim = b"deterministic-sim-chunk-payload";
    let meta = b"repeated-metadata-repeated-metadata-repeated-metadata-repeated-metadata";
    let verts = [0x5Au8; 64];
    let chunks = [
        L3d2ChunkSpec {
            tag: *b"SIM0",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: sim,
        },
        L3d2ChunkSpec {
            tag: *b"META",
            codec: ChunkCodec::Deflate,
            align_log2: 4,
            flags: 3,
            raw: meta,
        },
        L3d2ChunkSpec {
            tag: *b"VERT",
            codec: ChunkCodec::Raw,
            align_log2: 5,
            flags: 0,
            raw: &verts,
        },
        L3d2ChunkSpec {
            tag: *b"EMPT",
            codec: ChunkCodec::Deflate,
            align_log2: 4,
            flags: 0,
            raw: b"",
        },
    ];
    let mut header = sample_header(L3d2Profile::DesktopBc);
    header.header_flags = 1;

    let first = write_l3d2_container(&header, &chunks).expect("first encode");
    let second = write_l3d2_container(&header, &chunks).expect("second encode");
    assert_eq!(first, second);
    assert_eq!(&first[0..4], &L3D2_MAGIC);
    assert_eq!(u16::from_le_bytes([first[4], first[5]]), L3D2_VERSION);

    let view = L3dView::parse(&first).expect("parse");
    view.verify_full_sha256().expect("sha256");

    let h = view.header();
    assert_eq!(h.header_flags, 1);
    assert_eq!(h.profile, L3d2Profile::DesktopBc);
    assert_eq!(h.chunk_count, 4);
    assert_eq!(h.total_byte_len as usize, first.len());
    assert_eq!(h.sim_fingerprint, [0x11; 32]);
    assert_eq!(h.render_fingerprint, [0x22; 32]);
    let expected_sim_sha: [u8; 32] = Sha256::digest(sim).into();
    assert_eq!(h.sim_sha256, expected_sim_sha);

    for spec in &chunks {
        let entry = view.chunk_entry(spec.tag).expect("chunk entry");
        let align = 1u32 << spec.align_log2;
        assert_eq!(entry.byte_offset % align, 0);
        assert_eq!(entry.flags, spec.flags);
        assert_eq!(entry.raw_len as usize, spec.raw.len());
        assert_eq!(entry.codec, spec.codec);
    }

    match view.chunk_bytes(*b"SIM0").expect("SIM0") {
        Cow::Borrowed(slice) => assert_eq!(slice, sim),
        Cow::Owned(_) => panic!("expected Borrowed for Raw SIM0"),
    }
    match view.chunk_bytes(*b"VERT").expect("VERT") {
        Cow::Borrowed(slice) => assert_eq!(slice, &verts),
        Cow::Owned(_) => panic!("expected Borrowed for Raw VERT"),
    }
    match view.chunk_bytes(*b"META").expect("META") {
        Cow::Owned(buf) => assert_eq!(buf.as_slice(), meta),
        Cow::Borrowed(_) => panic!("expected Owned for Deflate META"),
    }
    match view.chunk_bytes(*b"EMPT").expect("EMPT") {
        Cow::Owned(buf) => assert!(buf.is_empty()),
        Cow::Borrowed(_) => panic!("expected Owned for Deflate EMPT"),
    }
    assert!(view.chunk_entry(*b"NOPE").is_none());
    assert_invalid_l3d(view.chunk_bytes(*b"NOPE"));
}

#[test]
fn empty_chunk_container_is_160_bytes_with_zero_sim_sha() {
    let bytes = write_l3d2_container(&sample_header(L3d2Profile::MobileEtc2), &[]).expect("encode");
    assert_eq!(bytes.len(), 160);
    let view = L3dView::parse(&bytes).expect("parse");
    view.verify_full_sha256().expect("sha256");
    assert_eq!(view.header().sim_sha256, [0u8; 32]);
    assert_eq!(view.header().chunk_count, 0);
}

#[test]
fn rejects_truncated_bad_magic_version_and_header_fields() {
    assert_invalid_l3d(L3dView::parse(&[0u8; 159]));

    let base = build_two_chunk_raw();

    let mut bad_magic = base.clone();
    bad_magic[0..4].copy_from_slice(b"L3D1");
    assert_invalid_l3d(L3dView::parse(&bad_magic));

    let mut bad_ver = base.clone();
    patch_u16(&mut bad_ver, 4, 3);
    assert_invalid_l3d(L3dView::parse(&bad_ver));

    let mut bad_flags = base.clone();
    patch_u16(&mut bad_flags, 6, 2);
    assert_invalid_l3d(L3dView::parse(&bad_flags));

    let mut bad_profile = base.clone();
    bad_profile[8] = 99;
    assert_invalid_l3d(L3dView::parse(&bad_profile));

    let mut bad_count = base.clone();
    bad_count[9] = 17;
    assert_invalid_l3d(L3dView::parse(&bad_count));

    let mut bad_res = base.clone();
    bad_res[10] = 1;
    assert_invalid_l3d(L3dView::parse(&bad_res));

    let mut bad_len = base.clone();
    patch_u32(&mut bad_len, 12, base.len() as u32 - 1);
    assert_invalid_l3d(L3dView::parse(&bad_len));

    let mut bad_pad = base;
    bad_pad[112] = 0xFF;
    assert_invalid_l3d(L3dView::parse(&bad_pad));
}

#[test]
fn rejects_misaligned_overlapping_out_of_bounds_and_invalid_entries() {
    let base = build_two_chunk_raw();
    let dir0 = L3D2_HEADER_LEN;
    let dir1 = L3D2_HEADER_LEN + 32;

    let mut misaligned = base.clone();
    let orig_off = u32::from_le_bytes(misaligned[dir0 + 8..dir0 + 12].try_into().unwrap());
    let orig_len = u32::from_le_bytes(misaligned[dir0 + 12..dir0 + 16].try_into().unwrap());
    patch_u32(&mut misaligned, dir0 + 8, orig_off + 1);
    patch_u32(&mut misaligned, dir0 + 12, orig_len - 1);
    patch_u32(&mut misaligned, dir0 + 16, orig_len - 1);
    let crc = crc32_ieee(&misaligned[orig_off as usize + 1..orig_off as usize + orig_len as usize]);
    patch_u32(&mut misaligned, dir0 + 20, crc);
    assert_invalid_l3d(L3dView::parse(&misaligned));

    let mut overlap = base.clone();
    let c0_off = u32::from_le_bytes(overlap[dir0 + 8..dir0 + 12].try_into().unwrap());
    patch_u32(&mut overlap, dir1 + 8, c0_off);
    let c1_len = u32::from_le_bytes(overlap[dir1 + 12..dir1 + 16].try_into().unwrap());
    let c1_crc = crc32_ieee(&overlap[c0_off as usize..c0_off as usize + c1_len as usize]);
    patch_u32(&mut overlap, dir1 + 20, c1_crc);
    assert_invalid_l3d(L3dView::parse(&overlap));

    let mut past_trailer = base.clone();
    let c1_off = u32::from_le_bytes(past_trailer[dir1 + 8..dir1 + 12].try_into().unwrap());
    let new_len = (past_trailer.len() - 31 - c1_off as usize) as u32;
    patch_u32(&mut past_trailer, dir1 + 12, new_len);
    patch_u32(&mut past_trailer, dir1 + 16, new_len);
    assert_invalid_l3d(L3dView::parse(&past_trailer));

    let mut in_dir = base.clone();
    patch_u32(&mut in_dir, dir0 + 8, 128);
    assert_invalid_l3d(L3dView::parse(&in_dir));

    let mut raw_mismatch = base.clone();
    patch_u32(&mut raw_mismatch, dir0 + 16, orig_len + 4);
    assert_invalid_l3d(L3dView::parse(&raw_mismatch));

    let mut bad_entry_res = base.clone();
    bad_entry_res[dir0 + 24] = 1;
    assert_invalid_l3d(L3dView::parse(&bad_entry_res));

    let mut dup_tag = base;
    dup_tag[dir1..dir1 + 4].copy_from_slice(b"SIM0");
    assert_invalid_l3d(L3dView::parse(&dup_tag));
}

#[test]
fn rejects_flipped_payload_byte_and_flipped_footer_byte() {
    let base = build_two_chunk_raw();
    let view = L3dView::parse(&base).expect("parse");
    let sim_off = view.chunk_entry(*b"SIM0").expect("SIM0").byte_offset as usize;

    let mut bad_payload = base.clone();
    bad_payload[sim_off] ^= 0x01;
    assert_invalid_l3d(L3dView::parse(&bad_payload));

    let mut bad_footer = base;
    let last = bad_footer.len() - 1;
    bad_footer[last] ^= 0x80;
    let view_bad_footer =
        L3dView::parse(&bad_footer).expect("parse ignores trailer until verified");
    assert_invalid_l3d(view_bad_footer.verify_full_sha256());
}

#[test]
fn rejects_zip_bomb_raw_len_and_wrong_inflated_len() {
    let chunks = [L3d2ChunkSpec {
        tag: *b"TEXD",
        codec: ChunkCodec::Deflate,
        align_log2: 4,
        flags: 0,
        raw: &[0u8; 256],
    }];
    let base =
        write_l3d2_container(&sample_header(L3d2Profile::Portable), &chunks).expect("encode");

    for (tag, limit) in [
        (*b"TEXD", MAX_RAW_TEXTURE_BYTES),
        (*b"VERT", MAX_RAW_CHUNK_BYTES),
    ] {
        let mut bomb = base.clone();
        bomb[L3D2_HEADER_LEN..L3D2_HEADER_LEN + 4].copy_from_slice(&tag);
        patch_u32(&mut bomb, L3D2_HEADER_LEN + 16, limit as u32);
        assert!(L3dView::parse(&bomb).is_ok());
        patch_u32(&mut bomb, L3D2_HEADER_LEN + 16, limit as u32 + 1);
        assert_invalid_l3d(L3dView::parse(&bomb));
    }

    let mut wrong_raw = base.clone();
    patch_u32(&mut wrong_raw, L3D2_HEADER_LEN + 16, 128);
    let view = L3dView::parse(&wrong_raw).expect("parse succeeds for within-limit raw_len");
    assert_invalid_l3d(view.chunk_bytes(*b"TEXD"));

    let mut too_big_raw = base;
    patch_u32(&mut too_big_raw, L3D2_HEADER_LEN + 16, 512);
    let view2 = L3dView::parse(&too_big_raw).expect("parse succeeds for within-limit raw_len");
    assert_invalid_l3d(view2.chunk_bytes(*b"TEXD"));
}

#[test]
fn writer_rejects_invalid_headers_and_chunk_specs() {
    let mut bad_h = sample_header(L3d2Profile::Portable);
    bad_h.header_flags = 4;
    assert_invalid_l3d(write_l3d2_container(&bad_h, &[]));

    let dup = [
        L3d2ChunkSpec {
            tag: *b"SIM0",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: b"a",
        },
        L3d2ChunkSpec {
            tag: *b"SIM0",
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: b"b",
        },
    ];
    assert_invalid_l3d(write_l3d2_container(
        &sample_header(L3d2Profile::Portable),
        &dup,
    ));

    let bad_align = [L3d2ChunkSpec {
        tag: *b"SIM0",
        codec: ChunkCodec::Raw,
        align_log2: 17,
        flags: 0,
        raw: b"a",
    }];
    assert_invalid_l3d(write_l3d2_container(
        &sample_header(L3d2Profile::Portable),
        &bad_align,
    ));

    let tags: [[u8; 4]; 17] =
        std::array::from_fn(|i| [b'C', b'H', b'0' + (i / 10) as u8, b'0' + (i % 10) as u8]);
    let too_many: Vec<L3d2ChunkSpec<'_>> = tags
        .iter()
        .map(|&tag| L3d2ChunkSpec {
            tag,
            codec: ChunkCodec::Raw,
            align_log2: 4,
            flags: 0,
            raw: b"",
        })
        .collect();
    assert_invalid_l3d(write_l3d2_container(
        &sample_header(L3d2Profile::Portable),
        &too_many,
    ));
}

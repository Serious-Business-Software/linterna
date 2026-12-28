//! The packed form of a cloud of splats: what goes in comes out, and nothing else does or breaks the reader.

use assets3d::{
    Asset3dError, ChunkCodec, L3d2ChunkSpec, L3d2Header, L3dView, MAX_SPLATS, ModelAsset3d,
    SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d, write_l3d2_container,
};
use proptest::prelude::*;

const ONE: u32 = 0x3F80_0000;

fn splat(i: usize) -> Splat3d {
    let byte = |k: usize| (i * k % 251) as u8;
    Splat3d {
        place: [i as u16 & 0x7FFF, 0x7FFF - (i as u16 & 0xFF), 3],
        left_out: (i % 4) as u8,
        turn: [byte(3), byte(5), byte(7)],
        size: [byte(11), byte(13), byte(17)],
        color: [byte(19), byte(23), byte(29), 255],
    }
}

fn cloud(count: usize) -> SplatCloudAsset3d {
    let block = |i: usize| SplatBlock3d {
        origin: [ONE, i as u32, 0xBF80_0000],
        step: ONE,
    };
    SplatCloudAsset3d {
        blocks: (0..count.div_ceil(SPLATS_IN_BLOCK)).map(block).collect(),
        splats: (0..count).map(splat).collect(),
    }
}

/// A container with a sound checksum around `raw`, so that only the chunk's own checks can refuse it.
fn container(tag: [u8; 4], raw: &[u8]) -> Vec<u8> {
    let chunk = L3d2ChunkSpec {
        tag,
        codec: ChunkCodec::Deflate,
        align_log2: 0,
        flags: 0,
        raw,
    };
    write_l3d2_container(&L3d2Header::default(), &[chunk]).unwrap()
}

fn raw(cloud: &SplatCloudAsset3d) -> Vec<u8> {
    let bytes = cloud.encode().unwrap();
    let view = L3dView::parse(&bytes).unwrap();
    view.chunk_bytes(*b"SPLT").unwrap().into_owned()
}

fn problem(raw: &[u8]) -> &'static str {
    match SplatCloudAsset3d::decode(&container(*b"SPLT", raw)) {
        Err(Asset3dError::InvalidL3d(what)) => what,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_cloud_comes_back_as_it_was() {
    for count in [1, 254, 255, 256, 1000] {
        let cloud = cloud(count);
        let bytes = cloud.encode().unwrap();
        assert_eq!(SplatCloudAsset3d::decode(&bytes).unwrap(), cloud, "{count}");
        assert_eq!(cloud.encode().unwrap(), bytes);
    }
}

#[test]
fn texels_are_blocks_of_256() {
    let cloud = cloud(300);
    let texels = cloud.texels();
    assert_eq!(texels.len(), 512);
    assert_eq!(texels[0], [ONE, 0, 0xBF80_0000, ONE]);
    assert_eq!(texels[1], cloud.splats[0].words());
    assert_eq!(texels[255], cloud.splats[254].words());
    assert_eq!(texels[256], [ONE, 1, 0xBF80_0000, ONE]);
    assert_eq!(texels[257], cloud.splats[255].words());
    assert_eq!(texels[511], [0; 4]);
}

#[test]
fn a_splat_has_a_fixed_place_for_each_part() {
    let splat = Splat3d {
        place: [0x0102, 0x7FFF, 0x0506],
        left_out: 3,
        turn: [7, 8, 9],
        size: [10, 11, 12],
        color: [13, 14, 15, 16],
    };
    let expected = [0xFFFF_8102, 0x0807_0506, 0x0C0B_0A09, 0x100F_0E0D];
    assert_eq!(splat.words(), expected);
}

#[test]
fn a_count_that_does_not_fit_is_refused() {
    let good = raw(&cloud(300));
    assert!(SplatCloudAsset3d::decode(&container(*b"SPLT", &good)).is_ok());
    // On a 32-bit machine 0x1000_0000 splats of 16 bytes overflow to nothing.
    for count in [0, MAX_SPLATS as u32 + 1, 0x1000_0000, u32::MAX] {
        let mut bad = good.clone();
        bad[4..8].copy_from_slice(&count.to_le_bytes());
        assert_eq!(problem(&bad), "splat count", "{count}");
    }
    let mut bad = good.clone();
    bad[4..8].copy_from_slice(&299u32.to_le_bytes());
    assert_eq!(problem(&bad), "splat length");
    assert_eq!(problem(&good[..good.len() - 1]), "splat length");
    assert_eq!(problem(&good[..7]), "eof");
    // More than any cloud needs is refused before it is inflated.
    assert_eq!(problem(&vec![0; 20 << 20]), "splat count");
}

#[test]
fn numbers_that_are_not_finite_or_far_too_large_are_refused() {
    let good = raw(&cloud(300));
    // Infinity, NaN and 2^25 for an origin; those, a negative step and 2^11 for a step.
    for (at, bits) in [
        (16, 0x7F80_0000u32),
        (20, 0xFFC0_0000),
        (24, 0x4C00_0000),
        (28, 0x7F80_0000),
        (28, 0x7FC0_0000),
        (28, 0xBF80_0000),
        (28, 0x4500_0000),
    ] {
        let mut bad = good.clone();
        bad[at..at + 4].copy_from_slice(&bits.to_le_bytes());
        assert_eq!(problem(&bad), "splat block", "{at} {bits:x}");
    }
}

#[test]
fn a_cloud_that_breaks_the_rules_is_not_written() {
    assert!(SplatCloudAsset3d::default().encode().is_err());
    let mut wrong = cloud(300);
    wrong.blocks.pop();
    assert!(wrong.encode().is_err());
    let mut wrong = cloud(3);
    wrong.splats[1].place[2] = 0x8000;
    assert!(wrong.encode().is_err());
    let mut wrong = cloud(3);
    wrong.splats[1].left_out = 4;
    assert!(wrong.encode().is_err());
}

#[test]
fn a_model_is_not_a_cloud_and_a_cloud_is_not_a_model() {
    let model = container(*b"META", &[0; 64]);
    assert!(SplatCloudAsset3d::decode(&model).is_err());
    assert!(ModelAsset3d::decode_l3d(&cloud(9).encode().unwrap()).is_err());
    assert!(SplatCloudAsset3d::decode(b"").is_err());
}

proptest! {
    #[test]
    fn no_bytes_break_the_reader(
        count in 1usize..600,
        edits in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..6),
        cut in any::<prop::sample::Index>(),
        shorten in any::<bool>(),
    ) {
        let mut bytes = raw(&cloud(count));
        for (at, value) in edits {
            let at = at.index(bytes.len());
            bytes[at] = value;
        }
        if shorten {
            bytes.truncate(cut.index(bytes.len()));
        }
        // A cloud that is read has a splat for every texel its blocks promise.
        if let Ok(cloud) = SplatCloudAsset3d::decode(&container(*b"SPLT", &bytes)) {
            prop_assert_eq!(cloud.texels().len(), cloud.blocks.len() * 256);
            prop_assert!(cloud.encode().is_ok());
        }
        let _ = SplatCloudAsset3d::decode(&bytes);
    }
}

//! The way each splat of a cloud faces, how it shines and the bones that move it: what goes in comes out, a pack without them is as it
//! was, and damage is named.

use assets3d::{
    Asset3dError, ChunkCodec, L3d2ChunkSpec, L3d2Header, L3dView, SPLATS_IN_BLOCK, Splat3d,
    SplatBlock3d, SplatBones3d, SplatCloudAsset3d, SplatExtras3d, SplatFacing3d, SplatShine3d,
    SplatSkin3d, write_l3d2_container,
};
use proptest::prelude::*;

const ONE: u32 = 0x3F80_0000;

fn cloud(count: usize) -> SplatCloudAsset3d {
    SplatCloudAsset3d {
        blocks: vec![SplatBlock3d::default(); count.div_ceil(SPLATS_IN_BLOCK)],
        splats: vec![Splat3d::default(); count],
    }
}

fn extras(count: usize, joints: usize) -> SplatExtras3d {
    let byte = |i: usize, k: usize| (i * k % 251) as u8;
    let facing = |i| SplatFacing3d {
        around: [byte(i, 3), byte(i, 5)],
        sure: byte(i, 7),
    };
    let shine = |i| SplatShine3d {
        rough: byte(i, 11),
        metal: byte(i, 13),
    };
    let bones = |i: usize| SplatBones3d {
        joints: [0, 1, 2, 3].map(|k| ((i + k) % joints) as u8),
        weights: [(i % 341) as u16, 341, 341],
    };
    let row = |i: usize| [ONE, i as u32, 0, 0xBF80_0000];
    SplatExtras3d {
        facings: (0..count).map(facing).collect(),
        shines: (0..count).map(shine).collect(),
        skin: Some(SplatSkin3d {
            from_rest: (0..joints).map(|j| [row(j), row(j + 1), row(7)]).collect(),
            splats: (0..count).map(bones).collect(),
        }),
    }
}

fn raw(bytes: &[u8], tag: [u8; 4]) -> Vec<u8> {
    let view = L3dView::parse(bytes).unwrap();
    view.chunk_bytes(tag).unwrap().into_owned()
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

fn problem<T: std::fmt::Debug>(found: Result<T, Asset3dError>) -> &'static str {
    match found {
        Err(Asset3dError::InvalidL3d(what)) => what,
        other => panic!("{other:?}"),
    }
}

fn bad_bones(raw: &[u8]) -> &'static str {
    problem(SplatSkin3d::decode(&container(*b"SPLB", raw), 300))
}

fn with(raw: &[u8], at: usize, bytes: &[u8]) -> Vec<u8> {
    let mut out = raw.to_vec();
    out[at..at + bytes.len()].copy_from_slice(bytes);
    out
}

#[test]
fn a_cloud_has_any_of_them_or_none() {
    let cloud = cloud(300);
    let all = extras(300, 256);
    for has in 0..8 {
        let [facings, skin, shines] = [1, 2, 4].map(|bit| has & bit != 0);
        let extras = SplatExtras3d {
            facings: all.facings.iter().copied().filter(|_| facings).collect(),
            shines: all.shines.iter().copied().filter(|_| shines).collect(),
            skin: all.skin.clone().filter(|_| skin),
        };
        let bytes = cloud.encode_with(&extras).unwrap();
        assert_eq!(SplatCloudAsset3d::decode(&bytes).unwrap(), cloud);
        assert_eq!(SplatFacing3d::decode(&bytes, 300).unwrap(), extras.facings);
        assert_eq!(SplatShine3d::decode(&bytes, 300).unwrap(), extras.shines);
        assert_eq!(SplatSkin3d::decode(&bytes, 300).unwrap(), extras.skin);
        let plain = bytes == cloud.encode().unwrap();
        assert_eq!(plain, has == 0);
    }
}

#[test]
fn the_words_have_a_fixed_place_for_each_part() {
    let facing = SplatFacing3d {
        around: [1, 2],
        sure: 3,
    };
    assert_eq!(facing.word(), 0x0003_0201);
    let mirror = SplatShine3d { rough: 0, metal: 9 };
    assert_eq!(mirror.word(), 0x0001_0900);
    let bones = SplatBones3d {
        joints: [1, 2, 3, 255],
        weights: [1023, 0, 1],
    };
    assert_eq!(bones.words(), [0xFF03_0201, 0x0010_03FF]);
}

#[test]
fn damaged_bones_are_named() {
    let good = raw(&cloud(300).encode_with(&extras(300, 4)).unwrap(), *b"SPLB");
    assert!(SplatSkin3d::decode(&container(*b"SPLB", &good), 300).is_ok());
    let word = |at, v: u32| with(&good, at, &v.to_le_bytes());
    assert_eq!(bad_bones(&word(0, 2)), "splat bones version");
    assert_eq!(bad_bones(&word(4, 301)), "splat bones count");
    for joints in [0, 257, u32::MAX] {
        assert_eq!(bad_bones(&word(8, joints)), "splat bones joint count");
    }
    assert_eq!(bad_bones(&word(8, 5)), "splat bones length");
    assert_eq!(bad_bones(&word(12, 1)), "reserved");
    for bits in [0x7F80_0000, 0x7FC0_0000, 0xFF80_0000, 0x4C00_0000] {
        assert_eq!(bad_bones(&word(16, bits)), "splat bones matrix");
    }
    // The splats start after the header and four matrices.
    let first = 16 + 4 * 48;
    assert_eq!(bad_bones(&with(&good, first, &[4])), "splat bones joint");
    // The highest byte of the first splat's weights, and then weights that add up to more than one.
    let last = first + 7 * 300;
    assert_eq!(bad_bones(&with(&good, last, &[0xFF])), "splat bones weight");
    assert_eq!(bad_bones(&with(&good, last, &[0x3F])), "splat bones weight");
    assert_eq!(bad_bones(&good[..good.len() - 1]), "splat bones length");
    assert_eq!(bad_bones(&good[..9]), "eof");
    // More than any cloud needs is refused before it is inflated.
    assert_eq!(bad_bones(&vec![0; 9 << 20]), "splat extras length");
}

#[test]
fn damaged_facings_are_named() {
    let good = raw(&cloud(300).encode_with(&extras(300, 4)).unwrap(), *b"SPLF");
    let bad = |raw: &[u8]| problem(SplatFacing3d::decode(&container(*b"SPLF", raw), 300));
    assert_eq!(bad(&with(&good, 0, &[9])), "splat facings version");
    assert_eq!(bad(&with(&good, 4, &[9])), "splat facings count");
    assert_eq!(bad(&with(&good, 8, &[9])), "reserved");
    assert_eq!(bad(&good[1..]), "splat facings version");
    assert_eq!(bad(&good[..100]), "splat facings length");
    assert_eq!(bad(&vec![0; 4 << 20]), "splat extras length");
}

#[test]
fn damaged_shines_are_named() {
    let good = raw(&cloud(300).encode_with(&extras(300, 4)).unwrap(), *b"SPLG");
    let bad = |raw: &[u8]| problem(SplatShine3d::decode(&container(*b"SPLG", raw), 300));
    assert_eq!(bad(&with(&good, 0, &[9])), "splat shines version");
    assert_eq!(bad(&with(&good, 4, &[9])), "splat shines count");
    assert_eq!(bad(&with(&good, 15, &[9])), "reserved");
    assert_eq!(bad(&good[..100]), "splat shines length");
    assert_eq!(bad(&vec![0; 3 << 20]), "splat extras length");
}

#[test]
fn extras_that_do_not_fit_the_cloud_are_not_written() {
    let refused = |extras: &SplatExtras3d| problem(cloud(300).encode_with(extras));
    let mut wrong = extras(300, 4);
    wrong.facings.pop();
    assert_eq!(refused(&wrong), "splat facings count");
    assert_eq!(refused(&extras(299, 4)), "splat facings count");
    let mut wrong = extras(300, 4);
    wrong.shines.pop();
    assert_eq!(refused(&wrong), "splat shines count");
    let skin = |change: fn(&mut SplatSkin3d)| {
        let mut wrong = extras(300, 4);
        change(wrong.skin.as_mut().unwrap());
        refused(&wrong)
    };
    let short = skin(|s| s.splats.truncate(1));
    assert_eq!(short, "splat bones count");
    let none = skin(|s| s.from_rest.clear());
    assert_eq!(none, "splat bones joint count");
    let heavy = skin(|s| s.splats[7].weights = [1000, 24, 0]);
    assert_eq!(heavy, "splat bones weight");
}

proptest! {
    #[test]
    fn no_bytes_break_the_readers(
        count in 1usize..300,
        edits in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..6),
        cut in any::<prop::sample::Index>(),
        shorten in any::<bool>(),
    ) {
        let whole = cloud(count).encode_with(&extras(count, 5)).unwrap();
        for tag in [*b"SPLF", *b"SPLG", *b"SPLB"] {
            let mut bytes = raw(&whole, tag);
            for (at, value) in &edits {
                let at = at.index(bytes.len());
                bytes[at] = *value;
            }
            if shorten {
                bytes.truncate(cut.index(bytes.len()));
            }
            let bytes = container(tag, &bytes);
            // What is read can be used: one for each splat, and bones that are there.
            if let Ok(Some(skin)) = SplatSkin3d::decode(&bytes, count) {
                prop_assert_eq!(skin.splats.len(), count);
                let joints = skin.from_rest.len();
                let there = |b: &SplatBones3d| b.joints.iter().all(|j| usize::from(*j) < joints);
                prop_assert!(skin.splats.iter().all(there));
            }
            let _ = SplatFacing3d::decode(&bytes, count);
            let _ = SplatShine3d::decode(&bytes, count);
        }
    }
}

//! The place of a blob tile among its 47 variants, worked out from the neighbours one by one.

use std::collections::BTreeSet;
use world::{AutoTileMask, blob_index, blob_mask};

/// A corner counts only between two sides that are both there. Sides are the even places.
fn without_loose_corners(near: [bool; 8]) -> u32 {
    (0..8)
        .filter(|&i| near[i] && (i % 2 == 0 || (near[i - 1] && near[(i + 1) % 8])))
        .map(|i| 1 << i)
        .sum()
}

#[test]
fn each_ring_of_neighbours_has_the_place_found_by_hand() {
    let rings: Vec<[bool; 8]> = (0..256u32)
        .map(|n| std::array::from_fn(|i| n >> i & 1 == 1))
        .collect();
    let kinds: BTreeSet<u32> = rings.iter().map(|&r| without_loose_corners(r)).collect();
    assert_eq!(kinds.len(), 47);
    for ring in rings {
        let kind = without_loose_corners(ring);
        let smaller = kinds.iter().filter(|&&k| k < kind).count();
        let mask = blob_mask(ring);
        assert_eq!(usize::from(blob_index(mask)), smaller, "{ring:?}");
        assert_eq!(AutoTileMask::Blob.index(mask), blob_index(mask));
    }
}

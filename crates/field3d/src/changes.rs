//! What differs between two states of a field, for a renderer that keeps the triangles of the last one.

use crate::chunk::{Chunk, SAMPLES, SIDE, Slot};
use crate::field::Field3;
use crate::surface::MARGIN;
use alloc::collections::BTreeSet;
use alloc::sync::Arc;
use alloc::vec::Vec;

/// The same samples. Chunks can be equal without being the same one, as after a rollback that dug again.
fn equal(a: &Slot, b: &Slot) -> bool {
    match (a, b) {
        (Slot::Stored(a), Slot::Stored(b)) if Arc::ptr_eq(a, b) => true,
        _ => a == b,
    }
}

/// Which blocks read a sample of a chunk, as one bit for each of the 27 around it. The block before a chunk reads its
/// first two layers, and the one after it reads its last two.
fn readers(i: usize) -> u32 {
    let along = |at: usize| [at < MARGIN, true, at >= SIDE - MARGIN];
    let [x, y, z] = [i % SIDE, i / SIDE % SIDE, i / SIDE / SIDE].map(along);
    let reads = |n: usize| x[n % 3] && y[n / 3 % 3] && z[n / 9];
    (0..27).fold(0, |bits, n| bits | u32::from(reads(n)) << n)
}

impl Field3 {
    /// How many bytes of ground this field keeps that `other` does not share with it. A clone shares all, and an edit
    /// takes about 8 KB for each chunk it changes.
    pub fn bytes_beside(&self, other: &Field3) -> u64 {
        let own = |slot: &Slot, beside: Option<&Slot>| match (slot, beside) {
            (Slot::Stored(a), Some(Slot::Stored(b))) => !Arc::ptr_eq(a, b),
            (Slot::Stored(_), _) => true,
            _ => false,
        };
        let edits = self.edits.iter();
        let mut chunks = edits
            .filter(|(at, slot)| own(slot, other.edits.get(at)))
            .count();
        if !Arc::ptr_eq(&self.base, &other.base) {
            chunks += self
                .base
                .slots
                .iter()
                .filter(|slot| own(slot, None))
                .count();
        }
        (chunks * size_of::<Chunk>()) as u64
    }

    /// The blocks whose [`surface`](Field3::surface) can differ from that in `before`, in the order of their numbers.
    /// `None` if the two were not made from the same ground, so that every block can.
    pub fn changed_blocks(&self, before: &Field3) -> Option<Vec<[u32; 3]>> {
        if !Arc::ptr_eq(&self.base, &before.base) && self.base != before.base {
            return None;
        }
        let blocks = self.blocks().map(|n| n as usize);
        let mut found = BTreeSet::new();
        let edited: BTreeSet<_> = self.edits.keys().chain(before.edits.keys()).collect();
        for &place in edited {
            let (now, old) = (self.slot(place), before.slot(place));
            if equal(now, old) {
                continue;
            }
            let differs = (0..SAMPLES).filter(|i| now.sample(*i) != old.sample(*i));
            let around = differs.fold(0, |bits, i| bits | readers(i));
            let place = place as usize;
            let chunk = [
                place % blocks[0],
                place / blocks[0] % blocks[1],
                place / blocks[0] / blocks[1],
            ];
            for n in (0..27).filter(|n| around >> n & 1 == 1) {
                let step = [n % 3, n / 3 % 3, n / 9];
                let block = [0, 1, 2].map(|k| (chunk[k] + step[k]).wrapping_sub(1));
                if (0..3).all(|k| block[k] < blocks[k]) {
                    found.insert(self.place_of(block));
                }
            }
        }
        let block = |place: u32| {
            let [nx, ny, _] = self.blocks();
            [place % nx, place / nx % ny, place / nx / ny]
        };
        Some(found.into_iter().map(block).collect())
    }
}

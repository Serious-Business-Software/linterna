//! Sixteen by sixteen by sixteen samples.

use alloc::sync::Arc;

pub const SIDE: usize = 16;
pub const SAMPLES: usize = SIDE * SIDE * SIDE;

/// The farthest a stored distance goes, in 64ths of a cell: just under two cells. It means "at least that far".
pub const FAR: i8 = 127;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// 64ths of a cell, below zero inside, never past [`FAR`] either way.
    pub distance: [i8; SAMPLES],
    pub material: [u8; SAMPLES],
}

/// A chunk, or what every sample of it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    Air,
    /// Solid and far from any surface, all of one material.
    Solid(u8),
    Stored(Arc<Chunk>),
}

/// Where a sample lies in its chunk. Only the lowest four bits of each number count.
pub fn index(x: usize, y: usize, z: usize) -> usize {
    (x % SIDE) + SIDE * ((y % SIDE) + SIDE * (z % SIDE))
}

impl Slot {
    /// The simplest form of a chunk, so that equal ground is stored equally.
    pub fn of(chunk: Chunk) -> Slot {
        let material = chunk.material[0];
        if chunk.distance.iter().all(|d| *d == FAR) {
            Slot::Air
        } else if chunk.distance.iter().all(|d| *d == -FAR)
            && chunk.material.iter().all(|m| *m == material)
        {
            Slot::Solid(material)
        } else {
            Slot::Stored(Arc::new(chunk))
        }
    }

    pub fn sample(&self, index: usize) -> (i8, u8) {
        match self {
            Slot::Air => (FAR, 0),
            Slot::Solid(material) => (-FAR, *material),
            Slot::Stored(chunk) => (chunk.distance[index], chunk.material[index]),
        }
    }
}

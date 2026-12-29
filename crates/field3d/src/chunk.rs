//! Sixteen by sixteen by sixteen samples.

use alloc::sync::Arc;
use fixed::StateHash;

pub const SIDE: usize = 16;
pub const SAMPLES: usize = SIDE * SIDE * SIDE;

/// The farthest a stored distance goes, in 64ths of a cell: just under two cells. It means "at least that far".
pub const FAR: i8 = 127;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// Of the two lists below, made with them. It stands first, so that comparing two different chunks ends early.
    hash: StateHash,
    /// 64ths of a cell, below zero inside, never past [`FAR`] either way.
    pub distance: [i8; SAMPLES],
    pub material: [u8; SAMPLES],
}

impl Chunk {
    pub fn new(distance: [i8; SAMPLES], material: [u8; SAMPLES]) -> Chunk {
        let mut words = [0u32; SAMPLES / 2];
        let (first, second) = words.split_at_mut(SAMPLES / 4);
        for (word, four) in first.iter_mut().zip(distance.as_chunks().0) {
            *word = u32::from_le_bytes(four.map(i8::cast_unsigned));
        }
        for (word, four) in second.iter_mut().zip(material.as_chunks().0) {
            *word = u32::from_le_bytes(*four);
        }
        Chunk {
            hash: StateHash::slot(0, &words),
            distance,
            material,
        }
    }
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

    /// What the slot adds to the hash of a field when it lies at `place`.
    pub fn hash(&self, place: u32) -> StateHash {
        let words = match self {
            Slot::Air => [0, 0, 0],
            Slot::Solid(material) => [1, u32::from(*material), 0],
            Slot::Stored(chunk) => [2, chunk.hash.a, chunk.hash.b],
        };
        StateHash::slot(place, &words)
    }

    pub fn samples(&self) -> ([i8; SAMPLES], [u8; SAMPLES]) {
        match self {
            Slot::Stored(chunk) => (chunk.distance, chunk.material),
            _ => {
                let (distance, material) = self.sample(0);
                ([distance; SAMPLES], [material; SAMPLES])
            }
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

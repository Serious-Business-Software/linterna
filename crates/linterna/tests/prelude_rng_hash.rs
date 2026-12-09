//! The prelude brings `Rng` for level generation and `HashState` for hashing game types.

use linterna::prelude::*;

struct Room {
    size: i32,
    lit: bool,
}

impl HashState for Room {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.size);
        h.write(&self.lit);
    }
}

fn level(seed: u32) -> Vec<Room> {
    let mut rng = Rng::new(seed);
    (0..4)
        .map(|_| Room {
            size: rng.range(3, 9),
            lit: rng.chance(1, 2),
        })
        .collect()
}

fn hash(rooms: &Vec<Room>) -> StateHash {
    let mut h = StateHasher::new();
    rooms.hash(&mut h);
    h.finish()
}

#[test]
fn a_level_built_from_a_seed_hashes_the_same_every_time() {
    assert_eq!(hash(&level(5)), hash(&level(5)));
    assert!(level(5).iter().all(|room| (3..9).contains(&room.size)));
}

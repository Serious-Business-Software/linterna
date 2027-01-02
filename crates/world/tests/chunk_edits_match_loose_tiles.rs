//! A map that is edited again and again keeps exactly the chunks that differ from what lies under them. Loose
//! tiles, kept one by one beside the map, say which those are.

use fixed::{rand, rand_below};
use game::StateHasher;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use world::{CHUNK_SIZE, Chunk, ChunkCoord, Tile, TileBase, TileCoord, TileMap};

const SIDE: i32 = CHUNK_SIZE as i32;

/// Few kinds, so that edits often bring back what was there. Some differ in one flag alone.
fn kind(n: u32) -> Tile {
    Tile {
        id: [0, 1, 1, 1, 2][n as usize],
        solid: n == 2,
        opaque: n == 3,
    }
}

/// Every third chunk is of one kind, the others are mixed.
fn generate(seed: u32, at: ChunkCoord) -> Chunk {
    let r = |n| rand_below(rand(seed, at.x as u32, at.y as u32, n), 5);
    let mut chunk = Chunk::filled(kind(r(1000)));
    if at.x.rem_euclid(3) != 0 {
        for n in 0..(SIDE * SIDE) as u32 {
            chunk.set([(n % 16) as u8, (n / 16) as u8], kind(r(n)));
        }
    }
    chunk
}

struct Loose {
    seed: u32,
    base: BTreeMap<ChunkCoord, Chunk>,
    tiles: BTreeMap<(i32, i32), Tile>,
}

impl Loose {
    fn under(&self, at: ChunkCoord) -> Chunk {
        let base = self.base.get(&at).cloned();
        base.unwrap_or_else(|| generate(self.seed, at))
    }

    fn get(&self, c: TileCoord) -> Tile {
        let (chunk, local) = c.split();
        let loose = self.tiles.get(&(c.x, c.y)).copied();
        loose.unwrap_or_else(|| self.under(chunk).get(local).unwrap())
    }

    /// Every chunk with a tile that is not what lies under it.
    fn edited(&self) -> BTreeMap<ChunkCoord, Chunk> {
        let coord = |&(x, y): &(i32, i32)| TileCoord { x, y }.split().0;
        let touched: BTreeSet<ChunkCoord> = self.tiles.keys().map(coord).collect();
        let mut out = BTreeMap::new();
        for at in touched {
            let under = self.under(at);
            let mut chunk = under.clone();
            for (&(x, y), &tile) in &self.tiles {
                let (home, local) = TileCoord { x, y }.split();
                if home == at {
                    chunk.set(local, tile);
                }
            }
            if chunk != under {
                out.insert(at, chunk);
            }
        }
        out
    }
}

fn check(map: &TileMap, loose: &Loose, at: &str) {
    let edited = loose.edited();
    let saved: Vec<(ChunkCoord, Chunk)> = match map.based_diff() {
        Some(diff) => diff.chunks,
        None => map.diff().chunks,
    }
    .into_iter()
    .map(|c| (c.coord, c.chunk))
    .collect();
    let want: Vec<(ChunkCoord, Chunk)> = edited.clone().into_iter().collect();
    assert!(saved == want, "{at}: other chunks are saved");

    // The same state as of a map that gets each chunk that differs at once.
    let mut h = StateHasher::new();
    h.write_u32(if map.base().is_some() {
        0x574f5232
    } else {
        0x574f5231
    });
    if let Some(base) = map.base() {
        h.write_u32(base.content_hash().a);
        h.write_u32(base.content_hash().b);
        h.write(&base.byte_len());
    }
    for word in [loose.seed, 4, edited.len() as u32, 0] {
        h.write_u32(word);
    }
    for (coord, chunk) in &edited {
        h.write_i32(coord.x);
        h.write_i32(coord.y);
        for n in 0..(SIDE * SIDE) as u32 {
            let t = chunk.get([(n % 16) as u8, (n / 16) as u8]).unwrap();
            h.write_u32(u32::from(t.id) | u32::from(t.solid) << 16 | u32::from(t.opaque) << 17);
        }
    }
    let mut got = StateHasher::new();
    map.hash(&mut got);
    assert_eq!(got.finish(), h.finish(), "{at}: hash");
}

#[test]
fn edited_chunks_match_loose_tiles() {
    let (mut back, mut same, mut stored) = (0, 0, 0);
    for seed in 0..40 {
        let r = |step, k, below| rand_below(rand(seed, step, k, 6), below);
        let mut loose = Loose {
            seed,
            base: BTreeMap::new(),
            tiles: BTreeMap::new(),
        };
        // A corner of four chunks, which lies at the zero point or at an end of the map.
        let corner = [0, i32::MIN + SIDE, i32::MAX - SIDE + 1][seed as usize % 3];
        // Small caches forget what lies under an edit.
        let mut map = TileMap::new(seed, 4, generate).with_chunk_cache(1 + seed as usize % 3);
        let mut revision = 0u64;
        let base = (seed % 4 > 1).then(|| {
            let at = TileCoord {
                x: corner,
                y: corner,
            }
            .split()
            .0;
            let left = ChunkCoord { x: at.x - 1, ..at };
            loose.base.insert(at, generate(seed + 1, at));
            loose.base.insert(left, Chunk::filled(kind(1)));
            Arc::new(TileBase::new(loose.base.clone()).unwrap())
        });
        if let Some(base) = &base {
            map = map.with_base(base.clone()).unwrap();
            revision += 1;
        }
        check(&map, &loose, "untouched");
        for step in 0..400 {
            // Few cells of each chunk, so that often the last edit of a chunk is taken back.
            let side = |k| corner + [-SIDE, -1, 0, SIDE - 1][r(step, k, 4) as usize];
            let c = TileCoord {
                x: side(0),
                y: side(1),
            };
            let (chunk, local) = c.split();
            let was = loose.get(c);
            let tile = match r(step, 2, 8) {
                0..=3 => loose.under(chunk).get(local).unwrap(),
                4 => was,
                _ => kind(r(step, 3, 5)),
            };
            let before = loose.edited().len();
            assert_eq!(map.set(c, tile), was, "map {seed}, step {step}");
            loose.tiles.insert((c.x, c.y), tile);
            revision += 1;
            assert_eq!(map.revision(), revision);
            assert_eq!(map.get(c), tile);
            let after = loose.edited().len();
            back += u32::from(after < before);
            stored += u32::from(after > before);
            same += u32::from(was == tile);
            check(&map, &loose, &format!("map {seed}, step {step}"));
            if r(step, 4, 40) == 0 {
                // A loaded map goes on like the one that was saved.
                map = match &base {
                    Some(base) => {
                        revision = 1;
                        let diff = map.based_diff().unwrap();
                        TileMap::from_based_diff(diff, base.clone(), 4, generate).unwrap()
                    }
                    None => {
                        revision = 0;
                        TileMap::from_diff(map.diff(), 4, generate).unwrap()
                    }
                };
            }
        }
    }
    assert!(
        back > 300 && stored > 300 && same > 2000,
        "{back} {stored} {same}"
    );
}

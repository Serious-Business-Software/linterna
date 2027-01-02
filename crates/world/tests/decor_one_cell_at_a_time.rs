//! Decoration passes give the layers a plain painter gives, who sets one cell at a time and asks for the layer
//! again at each.

use fixed::{mix32, rand, rand_below};
use game::StateHasher;
use std::collections::BTreeMap;
use world::rooms::{DECOR_STREAM, DecorMask, DecorOn, DecorPass, Level, PlacedRoom, decorate};
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileRect, blob_index, blob_mask};

const LAYERS: [&str; 4] = ["back", "", "art", "Art"];

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn paint(id: u16) -> Tile {
    Tile {
        id,
        solid: false,
        opaque: false,
    }
}

fn cells(r: TileRect) -> Vec<TileCoord> {
    let (w, h) = (r.size[0] as i32, r.size[1] as i32);
    (0..w * h)
        .map(|i| TileCoord {
            x: r.min.x + i % w,
            y: r.min.y + i / w,
        })
        .collect()
}

/// A level with its corner at negative places, and rooms that may lie over each other.
fn level(seed: u32) -> Level {
    let r = |n, k, below| rand_below(rand(seed, n, k, 9), below);
    let bounds = TileRect {
        min: TileCoord { x: -20, y: -7 },
        size: [40, 24],
    };
    let mut tiles = TileMap::new(seed, 0, empty);
    for (i, c) in cells(bounds).into_iter().enumerate() {
        // Open, a wall, or a ledge.
        let (id, solid) =
            [(0, false), (0, false), (1, true), (2, false)][r(i as u32, 0, 4) as usize];
        let opaque = solid;
        tiles.set(c, Tile { id, solid, opaque });
    }
    let room = |n: u32| PlacedRoom {
        node: n,
        template: String::new(),
        tag: String::new(),
        rect: TileRect {
            min: TileCoord {
                x: r(n, 1, 28) as i32 - 20,
                y: r(n, 2, 14) as i32 - 7,
            },
            size: [1 + r(n, 3, 12), 1 + r(n, 4, 10)],
        },
        parent: None,
        depth: 0,
        required: true,
        main_path: true,
        variants: BTreeMap::new(),
    };
    let mut level = Level {
        seed,
        attempt: 0,
        sub_seed: seed.wrapping_mul(77),
        recipe: String::new(),
        bounds,
        tiles,
        layers: BTreeMap::new(),
        rooms: (0..seed % 5).map(room).collect(),
        links: Vec::new(),
        objects: Vec::new(),
        start: None,
        exit: None,
        stats: Default::default(),
    };
    if seed % 2 == 1 {
        // A layer that is there already, made from another seed.
        let mut art = TileMap::new(seed + 1000, 0, empty);
        cells(bounds)
            .into_iter()
            .step_by(7)
            .for_each(|c| _ = art.set(c, paint(9)));
        level.layers.insert("art".into(), art);
    }
    level
}

fn pass(seed: u32, n: u32) -> DecorPass {
    let r = |k, below| rand_below(rand(seed, n, k, 10), below);
    let layer = LAYERS[r(0, 4) as usize].to_string();
    if r(1, 3) == 0 {
        let mask = [DecorMask::Blob, DecorMask::Edge][r(2, 2) as usize];
        // The ids may pass the end of their range and start again.
        let first = [0, 16, u16::MAX - 5][r(3, 3) as usize];
        return DecorPass::Autotile { layer, mask, first };
    }
    DecorPass::Scatter {
        layer,
        // The id 0 is written too, but leaves the cell free.
        tiles: (0..1 + r(4, 3) as u16).collect(),
        chance: [[0, 1], [1, 3], [1, 1]][r(5, 3) as usize],
        on: [
            DecorOn::Floor,
            DecorOn::Ceiling,
            DecorOn::Wall,
            DecorOn::Open,
        ][r(6, 4) as usize],
    }
}

/// What one pass writes, in order, worked out on the layers as they are before it.
fn strokes(level: &Level, i: u32, pass: &DecorPass) -> Vec<(TileCoord, u16)> {
    let solid = |c: TileCoord| {
        !level.rooms.iter().any(|r| cells(r.rect).contains(&c)) || level.tiles.get(c).solid
    };
    let ledge = |c| !level.tiles.get(c).solid && level.tiles.get(c).id != 0;
    let mut out = Vec::new();
    for c in level.rooms.iter().flat_map(|r| cells(r.rect)) {
        let by = |x, y| TileCoord {
            x: c.x + x,
            y: c.y + y,
        };
        match pass {
            DecorPass::Scatter {
                layer,
                tiles,
                chance,
                on,
            } => {
                let fits = match on {
                    DecorOn::Floor => solid(by(0, 1)) || ledge(by(0, 1)),
                    DecorOn::Ceiling => solid(by(0, -1)),
                    DecorOn::Wall => solid(by(-1, 0)) || solid(by(1, 0)),
                    DecorOn::Open => true,
                };
                let free = level.layers.get(layer).is_none_or(|m| m.get(c).id == 0);
                let dice = rand(level.sub_seed, c.x as u32, c.y as u32, DECOR_STREAM + i);
                let lucky = rand_below(dice, chance[1]) < chance[0];
                if fits && free && lucky && !solid(c) && !ledge(c) {
                    let pick = rand_below(mix32(dice), tiles.len() as u32);
                    out.push((c, tiles[pick as usize]));
                }
            }
            DecorPass::Autotile { mask, first, .. } if solid(c) => {
                let ring = [
                    (0, -1),
                    (1, -1),
                    (1, 0),
                    (1, 1),
                    (0, 1),
                    (-1, 1),
                    (-1, 0),
                    (-1, -1),
                ]
                .map(|(x, y)| solid(by(x, y)));
                let sides = [ring[0], ring[2], ring[4], ring[6]];
                let index = match mask {
                    DecorMask::Blob => blob_index(blob_mask(ring)),
                    DecorMask::Edge => (0..4).map(|k| u8::from(sides[k]) << k).sum(),
                };
                out.push((c, first.wrapping_add(u16::from(index))));
            }
            DecorPass::Autotile { .. } => {}
        }
    }
    out
}

fn hash(map: &TileMap) -> fixed::StateHash {
    let mut h = StateHasher::new();
    map.hash(&mut h);
    h.finish()
}

#[test]
fn layers_match_a_painter_who_sets_one_cell_at_a_time() {
    let (mut without, mut twice) = (0, 0);
    for seed in 0..60 {
        let mut got = level(seed);
        let mut want = got.clone();
        let passes: Vec<DecorPass> = (0..1 + seed % 6).map(|n| pass(seed, n)).collect();
        decorate(&mut got, &passes);
        for (i, pass) in passes.iter().enumerate() {
            let (DecorPass::Scatter { layer, .. } | DecorPass::Autotile { layer, .. }) = pass;
            let strokes = strokes(&want, i as u32, pass);
            without += u32::from(strokes.is_empty() && !want.layers.contains_key(layer));
            twice += u32::from(!strokes.is_empty() && want.layers.contains_key(layer));
            for (c, id) in strokes {
                want.layers
                    .entry(layer.clone())
                    .or_insert_with(|| TileMap::new(seed, 0, empty))
                    .set(c, paint(id));
            }
        }
        let names = |l: &Level| l.layers.keys().cloned().collect::<Vec<_>>();
        assert_eq!(names(&got), names(&want), "level {seed}");
        for (name, map) in &got.layers {
            let other = &want.layers[name];
            assert_eq!(map.diff(), other.diff(), "level {seed}, layer {name:?}");
            assert_eq!(hash(map), hash(other), "level {seed}, layer {name:?}");
            // One edit for each cell, also where the same tile is set again.
            assert_eq!(map.revision(), other.revision(), "level {seed}, {name:?}");
        }
        assert_eq!(got.tiles.revision(), want.tiles.revision());
        assert_eq!(got.digest(), want.digest(), "level {seed}");
    }
    assert!(without > 10 && twice > 20, "{without} {twice}");
}

//! Decoration passes and the game's hook (room generator contract, rule 18).

use super::{DecorMask, DecorOn, DecorPass, GenError, Level, Recipe, TemplateSet, generate};
use crate::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, blob_index, blob_mask, edge_mask};
use fixed::{Rng, mix32, rand, rand_below};
use std::collections::BTreeMap;

/// Scatter pass `i` draws from `fixed::rand(sub_seed, x, y, DECOR_STREAM + i)`.
pub const DECOR_STREAM: u32 = 0x2_0000;
/// The `generate_with` hook gets `Rng::with_stream(sub_seed, HOOK_STREAM)`.
pub const HOOK_STREAM: u32 = 0x3_0000;

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

/// Runs the recipe's decoration passes on a level, in order. They write only art layers, never
/// `Level::tiles`. Cells outside `bounds` or in no room count as solid; scatter passes only
/// write cells inside rooms.
pub fn decorate(level: &mut Level, passes: &[DecorPass]) {
    let b = level.bounds;
    let w = b.size[0] as usize;
    let mut inside = vec![false; w * b.size[1] as usize];
    for room in &level.rooms {
        for c in cells(room.rect) {
            inside[(c.y - b.min.y) as usize * w + (c.x - b.min.x) as usize] = true;
        }
    }
    let solid = |c: TileCoord| {
        let (x, y) = (i64::from(c.x - b.min.x), i64::from(c.y - b.min.y));
        let out = x < 0 || y < 0 || x >= w as i64 || y >= i64::from(b.size[1]);
        out || !inside[y as usize * w + x as usize] || level.tiles.get(c).solid
    };
    // One-way ledges take no scatter and count as floor for the cell above them.
    let ledge = |c: TileCoord| {
        let t = level.tiles.get(c);
        !t.solid && t.id != 0
    };
    let near = |c: TileCoord, dx: i32, dy: i32| {
        solid(TileCoord {
            x: c.x + dx,
            y: c.y + dy,
        })
    };
    let mut writes: Vec<(TileCoord, u16)> = Vec::new();
    for (i, pass) in passes.iter().enumerate() {
        let layer = match pass {
            DecorPass::Scatter {
                layer,
                tiles,
                chance,
                on,
            } => {
                let map = level.layers.get(layer);
                for c in level.rooms.iter().flat_map(|r| cells(r.rect)) {
                    let fits = match on {
                        DecorOn::Floor => near(c, 0, 1) || ledge(TileCoord { y: c.y + 1, ..c }),
                        DecorOn::Ceiling => near(c, 0, -1),
                        DecorOn::Wall => near(c, -1, 0) || near(c, 1, 0),
                        DecorOn::Open => true,
                    };
                    // Rooms never overlap, so a pass meets each cell once.
                    let taken = map.is_some_and(|m| m.get(c).id != 0);
                    if solid(c) || ledge(c) || !fits || taken {
                        continue;
                    }
                    let r = rand(
                        level.sub_seed,
                        c.x as u32,
                        c.y as u32,
                        DECOR_STREAM + i as u32,
                    );
                    if rand_below(r, chance[1]) < chance[0] {
                        let pick = rand_below(mix32(r), tiles.len() as u32) as usize;
                        writes.push((c, tiles[pick]));
                    }
                }
                layer
            }
            DecorPass::Autotile { layer, mask, first } => {
                for c in level
                    .rooms
                    .iter()
                    .flat_map(|r| cells(r.rect))
                    .filter(|&c| solid(c))
                {
                    let index = match mask {
                        DecorMask::Blob => blob_index(blob_mask([
                            near(c, 0, -1),
                            near(c, 1, -1),
                            near(c, 1, 0),
                            near(c, 1, 1),
                            near(c, 0, 1),
                            near(c, -1, 1),
                            near(c, -1, 0),
                            near(c, -1, -1),
                        ])),
                        DecorMask::Edge => edge_mask([
                            near(c, 0, -1),
                            near(c, 1, 0),
                            near(c, 0, 1),
                            near(c, -1, 0),
                        ]),
                    };
                    writes.push((c, first.wrapping_add(u16::from(index))));
                }
                layer
            }
        };
        flush(&mut level.layers, level.seed, layer, &mut writes);
    }
}

fn flush(
    layers: &mut BTreeMap<String, TileMap>,
    seed: u32,
    layer: &str,
    writes: &mut Vec<(TileCoord, u16)>,
) {
    // A pass targets one layer. An empty pass must not create it.
    if writes.is_empty() {
        return;
    }
    let map = layers
        .entry(layer.to_owned())
        .or_insert_with(|| TileMap::new(seed, 0, empty));
    for (at, id) in writes.drain(..) {
        map.set(
            at,
            Tile {
                id,
                solid: false,
                opaque: false,
            },
        );
    }
}

fn cells(r: crate::TileRect) -> impl Iterator<Item = TileCoord> {
    let (w, h) = (r.size[0] as i32, r.size[1] as i32);
    (0..h).flat_map(move |y| {
        (0..w).map(move |x| TileCoord {
            x: r.min.x + x,
            y: r.min.y + y,
        })
    })
}

/// `generate`, then `decorate` gets the level and `Rng::with_stream(sub_seed, HOOK_STREAM)` to
/// place what the recipe cannot express (rule 18). The hook may change anything; a game that
/// edits collision there owns the result's traversability.
pub fn generate_with(
    templates: &TemplateSet,
    recipe: &Recipe,
    seed: u32,
    decorate: &mut dyn FnMut(&mut Level, &mut Rng),
) -> Result<Level, GenError> {
    let mut level = generate(templates, recipe, seed)?;
    let mut rng = Rng::with_stream(level.sub_seed, HOOK_STREAM);
    decorate(&mut level, &mut rng);
    Ok(level)
}

#[test]
fn flush_skips_empty_layers_and_preserves_write_order() {
    let mut layers = BTreeMap::new();
    let mut writes = Vec::new();
    flush(&mut layers, 42, "empty", &mut writes);
    assert!(layers.is_empty());
    let at = TileCoord { x: -1, y: 0 };
    writes.extend([(at, 2), (at, 7)]);
    flush(&mut layers, 42, "art", &mut writes);
    assert!(writes.is_empty());
    assert_eq!(layers["art"].get(at).id, 7);
    assert_eq!(layers["art"].revision(), 2);
}

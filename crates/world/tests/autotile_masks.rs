use std::collections::BTreeMap;

use world::{
    AutoTileMask, AutoTileRules, AutotileLayer, BLOB_MASKS, Chunk, ChunkCoord, TerrainId,
    TerrainRule, Tile, TileCoord, TileMap, blob_index, blob_mask, edge_mask, reduce_blob,
    wang_mask,
};

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn tile_id(map: &TileMap, x: i32, y: i32) -> u16 {
    map.get(at(x, y)).id
}

fn variants(count: u16) -> BTreeMap<u8, u16> {
    (0..count).map(|index| (index as u8, 100 + index)).collect()
}

fn terrain_rule(mask: AutoTileMask) -> TerrainRule {
    let count = match mask {
        AutoTileMask::Edge | AutoTileMask::Wang => 16,
        AutoTileMask::Blob => 47,
    };
    TerrainRule::new(variants(count))
}

fn layer(mask: AutoTileMask, cells: &[(i32, i32)]) -> (AutotileLayer, TileMap) {
    let mut rules = AutoTileRules::new(mask);
    rules.add_terrain(1, terrain_rule(mask));
    let mut layer = AutotileLayer::new(rules);
    let mut map = TileMap::new(0, 0, empty);
    for &(x, y) in cells {
        layer.set_terrain(&mut map, at(x, y), Some(1));
    }
    layer.apply(&mut map);
    (layer, map)
}

#[test]
fn edge_masks_cover_corners_t_junctions_lone_and_full() {
    assert_eq!(edge_mask([false; 4]), 0);
    assert_eq!(edge_mask([true, false, false, false]), 1);
    assert_eq!(edge_mask([false, true, false, false]), 2);
    assert_eq!(edge_mask([false, false, true, false]), 4);
    assert_eq!(edge_mask([false, false, false, true]), 8);
    assert_eq!(edge_mask([true, true, false, true]), 11);
    assert_eq!(edge_mask([true; 4]), 15);

    let (_, lone) = layer(AutoTileMask::Edge, &[(0, 0)]);
    assert_eq!(tile_id(&lone, 0, 0), 100);

    let (_, full) = layer(
        AutoTileMask::Edge,
        &[
            (0, 0),
            (0, -1),
            (1, 0),
            (0, 1),
            (-1, 0),
            (1, -1),
            (1, 1),
            (-1, 1),
            (-1, -1),
        ],
    );
    assert_eq!(tile_id(&full, 0, 0), 115);

    let (_, corner) = layer(AutoTileMask::Edge, &[(0, 0), (0, -1), (1, 0)]);
    assert_eq!(tile_id(&corner, 0, 0), 103);

    let (_, tee) = layer(AutoTileMask::Edge, &[(0, 0), (0, -1), (1, 0), (-1, 0)]);
    assert_eq!(tile_id(&tee, 0, 0), 111);

    let (_, line) = layer(AutoTileMask::Edge, &[(0, 0), (0, -1), (0, 1)]);
    assert_eq!(tile_id(&line, 0, 0), 105);
}

#[test]
fn blob_masks_normalize_diagonals_and_reduce_to_47() {
    assert_eq!(BLOB_MASKS.len(), 47);
    let unique: std::collections::BTreeSet<_> = BLOB_MASKS.iter().copied().collect();
    assert_eq!(unique.len(), 47);
    for &mask in &BLOB_MASKS {
        assert_eq!(reduce_blob(mask), mask);
    }
    for mask in 0..=255u8 {
        let reduced = reduce_blob(mask);
        assert!(BLOB_MASKS.contains(&reduced), "mask {mask} -> {reduced}");
        assert!(blob_index(mask) < 47);
    }

    assert_eq!(blob_mask([false; 8]), 0);
    assert_eq!(
        blob_mask([true, false, false, false, false, false, false, false]),
        1
    );
    assert_eq!(
        blob_mask([true, true, true, false, false, false, false, false]),
        7
    );
    assert_eq!(blob_mask([true; 8]), 255);

    assert_eq!(reduce_blob(2), 0);
    assert_eq!(reduce_blob(1 | 4 | 2), 1 | 4 | 2);
    assert_eq!(reduce_blob(1 | 4), 1 | 4);

    let (_, lone) = layer(AutoTileMask::Blob, &[(0, 0)]);
    assert_eq!(tile_id(&lone, 0, 0), 100);

    let (_, full) = layer(
        AutoTileMask::Blob,
        &[
            (0, 0),
            (0, -1),
            (1, -1),
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
        ],
    );
    assert_eq!(tile_id(&full, 0, 0), 146);

    let (_, corner) = layer(AutoTileMask::Blob, &[(0, 0), (0, -1), (1, -1), (1, 0)]);
    assert_eq!(
        tile_id(&corner, 0, 0),
        100 + u16::from(blob_index(1 | 4 | 2))
    );

    let (_, tee) = layer(
        AutoTileMask::Blob,
        &[(0, 0), (0, -1), (1, -1), (1, 0), (-1, -1), (-1, 0)],
    );
    let mask = 1 | 2 | 4 | 64 | 128;
    assert_eq!(tile_id(&tee, 0, 0), 100 + u16::from(blob_index(mask)));
}

#[test]
fn wang_masks_index_the_four_corners() {
    assert_eq!(wang_mask([false; 4]), 0);
    assert_eq!(wang_mask([true, false, false, false]), 1);
    assert_eq!(wang_mask([false, true, false, false]), 2);
    assert_eq!(wang_mask([false, false, true, false]), 4);
    assert_eq!(wang_mask([false, false, false, true]), 8);
    assert_eq!(wang_mask([true, false, false, true]), 9);
    assert_eq!(wang_mask([true; 4]), 15);

    let (_, lone) = layer(AutoTileMask::Wang, &[(0, 0)]);
    assert_eq!(tile_id(&lone, 0, 0), 100);

    let (_, all) = layer(
        AutoTileMask::Wang,
        &[
            (0, 0),
            (0, -1),
            (1, -1),
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
        ],
    );
    assert_eq!(tile_id(&all, 0, 0), 115);

    let (_, two) = layer(AutoTileMask::Wang, &[(0, 0), (-1, -1), (1, -1)]);
    assert_eq!(
        tile_id(&two, 0, 0),
        100 + u16::from(wang_mask([true, true, false, false]))
    );

    let (_, diagonal) = layer(AutoTileMask::Wang, &[(0, 0), (1, -1), (-1, 1)]);
    assert_eq!(tile_id(&diagonal, 0, 0), 110);
}

#[test]
fn terrain_flags_apply_to_every_variant() {
    let mut rules = AutoTileRules::new(AutoTileMask::Edge);
    let mut rule = terrain_rule(AutoTileMask::Edge);
    rule = rule.flags(true, true);
    rules.add_terrain(7, rule);
    let mut layer = AutotileLayer::new(rules);
    let mut map = TileMap::new(0, 0, empty);
    layer.set_terrain(&mut map, at(3, 4), Some(7));
    layer.apply(&mut map);
    let tile = map.get(at(3, 4));
    assert_eq!(
        tile,
        Tile {
            id: 100,
            solid: true,
            opaque: true,
        }
    );
    assert_eq!(layer.terrain(at(3, 4)), Some(7));
    assert_eq!(layer.terrain(at(3, 5)), None);
    assert_eq!(TerrainId::default(), 0);
}

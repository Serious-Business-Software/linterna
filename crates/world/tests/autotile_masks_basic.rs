use std::collections::BTreeMap;

use world::{
    AutoTileMask, AutoTileRules, BLOB_MASKS, TerrainId, TerrainRule, blob_index, blob_mask,
    edge_mask, reduce_blob, wang_mask,
};

#[test]
fn edge_and_wang_masks_index_cardinal_and_diagonal_neighbours() {
    assert_eq!(edge_mask([false; 4]), 0);
    assert_eq!(edge_mask([true, false, false, false]), 1);
    assert_eq!(edge_mask([false, true, false, false]), 2);
    assert_eq!(edge_mask([false, false, true, false]), 4);
    assert_eq!(edge_mask([false, false, false, true]), 8);
    assert_eq!(edge_mask([true, true, false, true]), 11);
    assert_eq!(edge_mask([true; 4]), 15);

    assert_eq!(wang_mask([false; 4]), 0);
    assert_eq!(wang_mask([true, false, false, false]), 1);
    assert_eq!(wang_mask([false, true, false, false]), 2);
    assert_eq!(wang_mask([false, false, true, false]), 4);
    assert_eq!(wang_mask([false, false, false, true]), 8);
    assert_eq!(wang_mask([true, false, false, true]), 9);
    assert_eq!(wang_mask([true; 4]), 15);

    assert_eq!(AutoTileMask::Edge.index(15), 15);
    assert_eq!(AutoTileMask::Wang.index(9), 9);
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
    assert_eq!(AutoTileMask::Blob.index(2), blob_index(2));
}

#[test]
fn terrain_rules_keep_variants_connections_and_flags() {
    let rule = TerrainRule::new(BTreeMap::from([(0, 10), (15, 11)]))
        .connects(2)
        .flags(true, true);
    assert_eq!(rule.variants.get(&0), Some(&10));
    assert_eq!(rule.variants.get(&15), Some(&11));
    assert_eq!(rule.connects.iter().copied().collect::<Vec<_>>(), vec![2]);
    assert!(rule.solid);
    assert!(rule.opaque);

    let mut rules = AutoTileRules::new(AutoTileMask::Edge);
    rules.add_terrain(1, rule.clone());
    rules.add_terrain(3, TerrainRule::default());
    assert_eq!(rules.mask, AutoTileMask::Edge);
    assert_eq!(rules.terrains.len(), 2);
    assert_eq!(rules.terrains.get(&1), Some(&rule));
    assert_eq!(
        rules.with_terrain(4, TerrainRule::default()).terrains.len(),
        3
    );
    assert_eq!(TerrainId::default(), 0);
}

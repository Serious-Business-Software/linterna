//! Test 12, part b (shapes and maps contract, fixed rule 3): a layer built on a `ShapeBase`
//! starts with the base's shapes, records edits to them in its overlay, saves only the base
//! reference and its edits, and refuses a different base. Part a is `tile_base.rs`.

use fixed::{Fx, StateHash, WorldPos};
use game::{HashState, StateHasher};
use std::sync::Arc;
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn at(x: i32, y: i32) -> Shape {
    let outer = [(x, y), (x + 3, y), (x, y + 3)]
        .iter()
        .map(|&(x, y)| w(x, y))
        .collect();
    Shape::from_world(
        ShapeClass(3),
        ShapeFlags::SOLID,
        0,
        WorldGeometry::Filled {
            outer,
            holes: vec![],
        },
    )
    .unwrap()
}

fn hash(layer: &ShapeLayer) -> StateHash {
    let mut h = StateHasher::new();
    layer.hash(&mut h);
    h.finish()
}

fn ids(layer: &ShapeLayer) -> Vec<u32> {
    layer.iter().map(|(id, _)| id.0).collect()
}

#[test]
fn shape_bases_save_by_content_hash() {
    let shapes = vec![
        (ShapeId(5), at(50, 0)),
        (ShapeId(2), at(20, 0)),
        (ShapeId(3), at(30, 0)),
    ];
    let base = Arc::new(ShapeBase::new(shapes.clone()).unwrap());
    let mut sorted = shapes.clone();
    sorted.sort_by_key(|(id, _)| *id);
    assert_eq!(*base, ShapeBase::new(sorted).unwrap());
    assert_ne!(
        base.content_hash(),
        ShapeBase::new(shapes[..2].to_vec()).unwrap().content_hash()
    );
    assert!(base.byte_len() > ShapeBase::new(vec![]).unwrap().byte_len());
    assert_eq!(ShapeBase::new(vec![]).unwrap().byte_len(), 8);
    let twice = vec![(ShapeId(2), at(0, 0)), (ShapeId(2), at(9, 0))];
    assert_eq!(
        ShapeBase::new(twice).unwrap_err(),
        ShapeError::DuplicateId(ShapeId(2))
    );
    assert_eq!(
        ShapeBase::new(vec![(ShapeId(0), at(0, 0))]).unwrap_err(),
        ShapeError::InvalidId
    );

    // A based layer starts with the base's shapes and its largest ID.
    let mut layer = ShapeLayer::with_base(Arc::clone(&base));
    assert_eq!(
        (layer.len(), layer.high_water(), ids(&layer)),
        (3, 5, vec![2, 3, 5])
    );
    assert_eq!(layer.get(ShapeId(3)), Some(&at(30, 0)));
    assert_eq!(
        layer.insert_with_id(ShapeId(4), at(0, 0)),
        Err(ShapeError::InvalidId)
    );
    let empty_hash = hash(&layer);
    assert_ne!(empty_hash, hash(&ShapeLayer::new()));

    // Edits land in the overlay; the base is never touched.
    assert_eq!(layer.insert(at(60, 0)).unwrap().0, ShapeId(6));
    assert_eq!(
        layer.remove(ShapeId(3)).unwrap(),
        ShapeChange::Removed(ShapeId(3))
    );
    assert_eq!(
        layer.remove(ShapeId(3)),
        Err(ShapeError::UnknownShape(ShapeId(3)))
    );
    assert_eq!(layer.get(ShapeId(3)), None);
    assert_eq!((layer.len(), ids(&layer)), (3, vec![2, 5, 6]));
    assert_eq!(
        ShapeLayer::with_base(Arc::clone(&base)).get(ShapeId(3)),
        Some(&at(30, 0))
    );
    assert_eq!(
        layer.shapes_touching(layer.chunks(ShapeId(2)).unwrap()),
        [ShapeId(2)]
    );

    // The save holds the reference, the removed base IDs and the overlay only.
    let diff = layer.diff();
    let reference = BaseRef {
        hash: base.content_hash(),
        len: base.byte_len(),
    };
    assert_eq!(
        (diff.base, diff.high_water, diff.removed.clone()),
        (Some(reference), 6, vec![ShapeId(3)])
    );
    assert_eq!(
        diff.shapes.iter().map(|(id, _)| id.0).collect::<Vec<_>>(),
        [6]
    );
    let json = serde_json::to_string(&diff).unwrap();
    let back: ShapeLayerDiff = serde_json::from_str(&json).unwrap();
    let loaded = ShapeLayer::from_diff(back.clone(), Some(Arc::clone(&base))).unwrap();
    assert_eq!(loaded, layer);
    assert_eq!(hash(&loaded), hash(&layer));
    assert_eq!(ids(&loaded), ids(&layer));
    // An equal base built separately loads the same save.
    let rebuilt = Arc::new(ShapeBase::new(shapes.clone()).unwrap());
    assert_eq!(
        ShapeLayer::from_diff(back.clone(), Some(rebuilt)).unwrap(),
        layer
    );

    // A different base, or none, is `BaseMismatch`; a based layer differs from an unbased one.
    let other = Arc::new(ShapeBase::new(vec![(ShapeId(2), at(20, 0))]).unwrap());
    assert_eq!(
        ShapeLayer::from_diff(back.clone(), Some(other)).unwrap_err(),
        ShapeError::BaseMismatch
    );
    assert_eq!(
        ShapeLayer::from_diff(back.clone(), None).unwrap_err(),
        ShapeError::BaseMismatch
    );
    let unbased = ShapeLayer::new().diff();
    assert_eq!(
        ShapeLayer::from_diff(unbased, Some(Arc::clone(&base))).unwrap_err(),
        ShapeError::BaseMismatch
    );

    // Malformed based saves.
    let refuse = |edit: &dyn Fn(&mut ShapeLayerDiff)| {
        let mut bad = back.clone();
        edit(&mut bad);
        ShapeLayer::from_diff(bad, Some(Arc::clone(&base))).unwrap_err()
    };
    assert_eq!(
        refuse(&|d| d.removed.push(ShapeId(4))),
        ShapeError::InvalidDiff
    );
    assert_eq!(
        refuse(&|d| d.removed.insert(0, ShapeId(5))),
        ShapeError::InvalidDiff
    );
    assert_eq!(
        refuse(&|d| d.removed = vec![ShapeId(3), ShapeId(3)]),
        ShapeError::InvalidDiff
    );
    assert_eq!(refuse(&|d| d.high_water = 4), ShapeError::InvalidDiff);
    assert_eq!(
        refuse(&|d| d.shapes.insert(0, (ShapeId(3), at(0, 0)))),
        ShapeError::InvalidDiff
    );

    // An overlay shape at a base ID replaces it; removing it then removes the base shape too.
    let mut replaced = back.clone();
    replaced.shapes.insert(0, (ShapeId(2), at(0, 9)));
    let mut edited = ShapeLayer::from_diff(replaced, Some(Arc::clone(&base))).unwrap();
    assert_eq!((edited.len(), edited.get(ShapeId(2))), (3, Some(&at(0, 9))));
    assert_ne!(hash(&edited), hash(&layer));
    edited.remove(ShapeId(2)).unwrap();
    assert_eq!((edited.len(), ids(&edited)), (2, vec![5, 6]));
    assert_eq!(edited.diff().removed, [ShapeId(2), ShapeId(3)]);

    // Same edits on equal bases hash equal, and every edit changes the hash.
    let mut again = ShapeLayer::with_base(Arc::new(ShapeBase::new(shapes).unwrap()));
    assert_eq!(hash(&again), empty_hash);
    again.insert(at(60, 0)).unwrap();
    again.remove(ShapeId(3)).unwrap();
    assert_eq!(hash(&again), hash(&layer));
}

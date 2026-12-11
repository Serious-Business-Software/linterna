//! Test 11, part a (shapes and maps contract, fixed rule 3): layer IDs, the live-count limit,
//! chunk lookups and the cached layer hash. Part b, `shape_layer_saves.rs`, covers saves.

use fixed::{Fx, WorldPos};
use game::{HashState, StateHasher};
use world::ChunkCoord;
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn triangle(points: [(i32, i32); 3]) -> Shape {
    let outer = points.iter().map(|&(x, y)| w(x, y)).collect();
    let geometry = WorldGeometry::Filled {
        outer,
        holes: vec![],
    };
    Shape::from_world(ShapeClass(2), ShapeFlags::SOLID, 0, geometry).unwrap()
}

fn at(x: i32, y: i32) -> Shape {
    triangle([(x, y), (x + 3, y), (x, y + 3)])
}

fn hash(layer: &ShapeLayer) -> fixed::StateHash {
    let mut h = StateHasher::new();
    layer.hash(&mut h);
    h.finish()
}

#[test]
fn shape_layer_ids_and_hash() {
    let mut layer = ShapeLayer::new();
    assert!(layer.is_empty());
    assert_eq!((layer.high_water(), layer.revision()), (0, 0));
    let empty = hash(&layer);

    // `insert` takes high_water + 1; `insert_with_id` needs an ID above the mark and moves it.
    assert_eq!(
        layer.insert(at(0, 0)).unwrap(),
        (ShapeId(1), ShapeChange::Added(ShapeId(1)))
    );
    assert_eq!(
        layer.insert_with_id(ShapeId(10), at(20, 0)).unwrap(),
        ShapeChange::Added(ShapeId(10))
    );
    assert_eq!(layer.insert(at(40, 0)).unwrap().0, ShapeId(11));
    for id in [0, 1, 5, 11] {
        assert_eq!(
            layer.insert_with_id(ShapeId(id), at(0, 9)),
            Err(ShapeError::InvalidId)
        );
    }
    // IDs never return, even after removal.
    assert_eq!(
        layer.remove(ShapeId(11)).unwrap(),
        ShapeChange::Removed(ShapeId(11))
    );
    assert_eq!(
        layer.remove(ShapeId(11)),
        Err(ShapeError::UnknownShape(ShapeId(11)))
    );
    assert_eq!(
        layer.insert_with_id(ShapeId(11), at(0, 9)),
        Err(ShapeError::InvalidId)
    );
    assert_eq!(layer.insert(at(40, 0)).unwrap().0, ShapeId(12));
    let ids: Vec<ShapeId> = layer.iter().map(|(id, _)| id).collect();
    assert_eq!(ids, [ShapeId(1), ShapeId(10), ShapeId(12)]);
    assert_eq!(layer.get(ShapeId(10)), Some(&at(20, 0)));
    assert_eq!(
        (layer.len(), layer.high_water(), layer.revision()),
        (3, 12, 5)
    );
    // Invalid shapes are refused before anything changes.
    let mut bad = at(0, 0);
    bad.data = 9;
    bad.anchor = WorldPos {
        chunk: [0, 0],
        local: [Fx(-1), Fx::ZERO],
    };
    assert!(layer.insert(bad).is_err());
    assert_eq!((layer.len(), layer.high_water()), (3, 12));

    // The last ID is u32::MAX - 1.
    let mut top = ShapeLayer::new();
    assert!(top.insert_with_id(ShapeId(u32::MAX - 1), at(0, 0)).is_ok());
    assert_eq!(top.insert(at(0, 0)), Err(ShapeError::IdSpaceFull));
    assert_eq!(
        top.insert_with_id(ShapeId(u32::MAX), at(0, 0)),
        Err(ShapeError::IdSpaceFull)
    );

    // The hash is cached per revision and changes with each edit; equal content hashes equal.
    let mut seen = vec![empty];
    let mut other = ShapeLayer::new();
    for (i, edit) in [0, 1, 2, 3].into_iter().enumerate() {
        match edit {
            0 => drop(other.insert(at(0, 0)).unwrap()),
            1 => drop(other.insert(at(5, 5)).unwrap()),
            2 => drop(other.remove(ShapeId(1)).unwrap()),
            _ => drop(other.insert_with_id(ShapeId(30), at(5, 5)).unwrap()),
        }
        let now = hash(&other);
        assert_eq!(hash(&other), now);
        assert!(!seen.contains(&now), "edit {i} kept an earlier hash");
        seen.push(now);
    }
    let mut same = ShapeLayer::new();
    same.insert_with_id(ShapeId(2), at(5, 5)).unwrap();
    same.insert_with_id(ShapeId(30), at(5, 5)).unwrap();
    assert_eq!(same, other);
    assert_eq!(hash(&same), hash(&other));
    assert_ne!(same.revision(), other.revision());

    // Canonicalized shapes give identical hashes whatever vertex or winding the author used.
    let mut first = ShapeLayer::new();
    first.insert(triangle([(0, 0), (3, 0), (0, 3)])).unwrap();
    let mut second = ShapeLayer::new();
    second.insert(triangle([(0, 3), (3, 0), (0, 0)])).unwrap();
    assert_eq!(hash(&first), hash(&second));

    // Chunk lookups: closed bounds, so a shape ending on a chunk line touches the next chunk.
    let mut map = ShapeLayer::new();
    let (inside, _) = map.insert(triangle([(1, 1), (5, 1), (1, 5)])).unwrap();
    let (edge, _) = map
        .insert(triangle([(10, 10), (16, 10), (10, 16)]))
        .unwrap();
    let (wide, _) = map
        .insert(triangle([(-20, -3), (40, -3), (-20, 40)]))
        .unwrap();
    let chunk = |x, y| ChunkCoord { x, y };
    assert_eq!(
        map.chunks(inside),
        Some(ChunkBounds {
            min: chunk(0, 0),
            end: chunk(1, 1)
        })
    );
    assert_eq!(
        map.chunks(edge),
        Some(ChunkBounds {
            min: chunk(0, 0),
            end: chunk(2, 2)
        })
    );
    assert_eq!(
        map.chunks(wide),
        Some(ChunkBounds {
            min: chunk(-2, -1),
            end: chunk(3, 3)
        })
    );
    assert_eq!(map.chunks(ShapeId(99)), None);
    let one = |x, y| ChunkBounds {
        min: chunk(x, y),
        end: chunk(x + 1, y + 1),
    };
    assert_eq!(map.shapes_touching(one(0, 0)), [inside, edge, wide]);
    assert_eq!(map.shapes_touching(one(1, 1)), [edge, wide]);
    assert_eq!(map.shapes_touching(one(-2, 2)), [wide]);
    assert!(map.shapes_touching(one(5, 5)).is_empty());

    // The live-count limit counts live shapes, not IDs.
    let mut full = ShapeLayer::new();
    let small = at(0, 0);
    for _ in 0..MAX_LIVE_SHAPES {
        full.insert(small.clone()).unwrap();
    }
    assert_eq!(full.insert(small.clone()), Err(ShapeError::TooManyShapes));
    full.remove(ShapeId(7)).unwrap();
    let next = ShapeId(MAX_LIVE_SHAPES as u32 + 1);
    assert_eq!(
        full.insert(small).unwrap(),
        (next, ShapeChange::Added(next))
    );
}

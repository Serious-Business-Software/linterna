//! Test 11, part b (shapes and maps contract, fixed rule 3): layer saves round trip through JSON,
//! loading checks every rule, and canonicalized shapes save to identical bytes.

use fixed::{Fx, StateHash, WorldPos};
use game::{HashState, StateHasher};
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn filled(points: &[(i32, i32)]) -> Shape {
    let outer = points.iter().map(|&(x, y)| w(x, y)).collect();
    Shape::from_world(
        ShapeClass(4),
        ShapeFlags::SOLID,
        77,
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

fn sample() -> ShapeLayer {
    let mut layer = ShapeLayer::new();
    let square = [(10, 10), (20, 10), (20, 20), (10, 20)];
    let outer = square.iter().map(|&(x, y)| w(x, y)).collect();
    let hole = [(12, 12), (12, 14), (14, 14)]
        .iter()
        .map(|&(x, y)| w(x, y))
        .collect();
    let geometry = WorldGeometry::Filled {
        outer,
        holes: vec![hole],
    };
    layer
        .insert(Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 0, geometry).unwrap())
        .unwrap();
    let road = WorldGeometry::Polyline {
        points: vec![w(-900, 5), w(-800, 9), w(-700, 5)],
        closed: false,
        ghost: [Some(w(-1000, 5)), None],
    };
    let flags = ShapeFlags::ONE_SIDED.union(ShapeFlags(1 << 12));
    layer
        .insert_with_id(
            ShapeId(9),
            Shape::from_world(ShapeClass(2), flags, 3, road).unwrap(),
        )
        .unwrap();
    layer.insert(filled(&[(0, 0), (5, 0), (0, 5)])).unwrap();
    layer.remove(ShapeId(1)).unwrap();
    layer
}

#[test]
fn shape_layer_saves_round_trip() {
    let layer = sample();
    let diff = layer.diff();
    assert_eq!((diff.version, diff.base, diff.high_water), (1, None, 10));
    assert!(diff.removed.is_empty());
    assert_eq!(
        diff.shapes.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [ShapeId(9), ShapeId(10)]
    );

    // JSON round trip: equal layer, equal hash, equal bytes again.
    let json = serde_json::to_string(&diff).unwrap();
    let back: ShapeLayerDiff = serde_json::from_str(&json).unwrap();
    assert_eq!(back, diff);
    let loaded = ShapeLayer::from_diff(back, None).unwrap();
    assert_eq!(loaded, layer);
    assert_eq!(hash(&loaded), hash(&layer));
    assert_eq!(serde_json::to_string(&loaded.diff()).unwrap(), json);
    assert_eq!((loaded.high_water(), loaded.revision()), (10, 0));
    let mut next = loaded.clone();
    assert_eq!(
        next.insert(filled(&[(0, 0), (1, 0), (0, 1)])).unwrap().0,
        ShapeId(11)
    );

    // Canonicalized shapes save to identical bytes and hash identically.
    let first = filled(&[(3, 3), (8, 3), (3, 8)]);
    let second = filled(&[(3, 8), (8, 3), (3, 3)]);
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&second).unwrap()
    );
    let (mut a, mut b) = (ShapeLayer::new(), ShapeLayer::new());
    a.insert(first).unwrap();
    b.insert(second).unwrap();
    assert_eq!(hash(&a), hash(&b));

    // Loading checks every rule before building anything.
    let refuse = |edit: &dyn Fn(&mut ShapeLayerDiff)| {
        let mut bad = diff.clone();
        edit(&mut bad);
        ShapeLayer::from_diff(bad, None)
    };
    assert_eq!(
        refuse(&|d| d.version = 2).unwrap_err(),
        ShapeError::InvalidDiff
    );
    assert_eq!(
        refuse(&|d| d.high_water = 9).unwrap_err(),
        ShapeError::InvalidDiff
    );
    assert_eq!(
        refuse(&|d| d.high_water = u32::MAX).unwrap_err(),
        ShapeError::InvalidDiff
    );
    assert_eq!(
        refuse(&|d| d.shapes.reverse()).unwrap_err(),
        ShapeError::InvalidDiff
    );
    assert_eq!(
        refuse(&|d| d.shapes[0].0 = ShapeId(0)).unwrap_err(),
        ShapeError::InvalidDiff
    );
    assert_eq!(
        refuse(&|d| d.shapes[0].0 = ShapeId(10)).unwrap_err(),
        ShapeError::InvalidDiff
    );
    assert_eq!(
        refuse(&|d| d.removed.push(ShapeId(1))).unwrap_err(),
        ShapeError::InvalidDiff
    );
    let reference = BaseRef {
        hash: StateHash { a: 1, b: 2 },
        len: 3,
    };
    assert_eq!(
        refuse(&|d| d.base = Some(reference)).unwrap_err(),
        ShapeError::BaseMismatch
    );
    assert_eq!(
        refuse(&|d| d.shapes[1].1.anchor = WorldPos {
            chunk: [0, 0],
            local: [Fx(-1), Fx::ZERO]
        })
        .unwrap_err(),
        ShapeError::OutOfRange
    );
    let json_ref = serde_json::to_string(&Some(reference)).unwrap();
    assert_eq!(
        serde_json::from_str::<Option<BaseRef>>(&json_ref).unwrap(),
        Some(reference)
    );

    // Deserializing a shape validates it: a hand-edited ring out of canonical order is refused.
    let triangle = serde_json::to_string(&filled(&[(0, 0), (5, 0), (0, 5)])).unwrap();
    assert!(serde_json::from_str::<Shape>(&triangle).is_ok());
    let rotated = triangle.replace(
        "[[0,0],[327680,0],[0,327680]]",
        "[[327680,0],[0,327680],[0,0]]",
    );
    assert_ne!(rotated, triangle);
    let error = serde_json::from_str::<Shape>(&rotated)
        .unwrap_err()
        .to_string();
    assert!(error.contains("NotCanonical"), "{error}");
    let both = triangle.replace(
        "\"polyline\":null",
        "\"polyline\":[[[0,0],[1,1]],false,[null,null]]",
    );
    assert!(serde_json::from_str::<Shape>(&both).is_err());
}

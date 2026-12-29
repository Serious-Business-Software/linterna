use physics::*;

#[test]
fn mixed_touching_bounds_match_exhaustive_pairs_on_both_axes() {
    let p = |x, y| Vec2Fx::new(Fx::from_int(x), Fx::from_int(y));
    for far in [p(100, 0), p(0, 100)] {
        let mut broad = BroadPhase::new();
        let cell = TileCoord { x: 0, y: 0 };
        let s = ColliderId(1);
        let t = ColliderId(2);
        broad.insert_segments(
            s,
            BodyId(1),
            &[(
                7,
                geom::Segment {
                    a: p(0, 0),
                    b: p(1, 0),
                    ghost: [None; 2],
                    sided: Sidedness::Two,
                },
            )],
        );
        broad.insert_tiles(
            t,
            BodyId(2),
            TileRect {
                min: cell,
                size: [1, 1],
            },
            &[cell],
        );
        let mut bounds = vec![(s, p(0, 0), p(1, 0)), (t, p(0, 0), p(1, 1))];
        for (i, pos) in [p(0, 0), p(2, 0), p(0, 2), p(-1, -1), far]
            .into_iter()
            .enumerate()
        {
            let id = ColliderId(3 + i as u64);
            let shape = Convex::from_parts_unchecked(vec![pos], Fx::ONE);
            broad.insert(id, BodyId(id.0), &shape);
            let (lo, hi) = shape.bounds();
            bounds.push((id, lo, hi));
        }
        let mut pairs = vec![];
        let mut tiles = vec![];
        let mut segments = vec![];
        for (i, &(a, lo, hi)) in bounds.iter().enumerate() {
            for &(b, min, max) in &bounds[i + 1..] {
                if lo.x <= max.x && lo.y <= max.y && min.x <= hi.x && min.y <= hi.y {
                    pairs.push((a, b));
                    if a == t || b == t {
                        tiles.push((a, b, cell));
                    } else if a == s {
                        segments.push((b, a, 7));
                    }
                }
            }
        }
        assert_eq!(broad.pairs(), pairs);
        assert_eq!(broad.tile_cell_pairs(), tiles);
        assert_eq!(broad.segment_pairs(), segments);
    }
}

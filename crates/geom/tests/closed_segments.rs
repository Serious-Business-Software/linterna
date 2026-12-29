use fixed::Vec2Fx;
use geom::raw::{on_segment, orient, segments_meet};
#[test]
fn closed_segment_bounds_match_exact_predicate() {
    use fixed::Fx;
    let points: Vec<_> = [i32::MIN, 0, 1, i32::MAX]
        .into_iter()
        .flat_map(|x| [-1, 0, 1].map(|y| Vec2Fx::new(Fx(x), Fx(y))))
        .collect();
    for &a in &points {
        for &b in &points {
            for &c in &points {
                for &d in &points {
                    let expected = {
                        let (d1, d2) = (orient(a, b, c).signum(), orient(a, b, d).signum());
                        let (d3, d4) = (orient(c, d, a).signum(), orient(c, d, b).signum());
                        (d1 * d2 < 0 && d3 * d4 < 0)
                            || on_segment(a, b, c)
                            || on_segment(a, b, d)
                            || on_segment(c, d, a)
                            || on_segment(c, d, b)
                    };
                    assert_eq!(segments_meet(a, b, c, d), expected);
                }
            }
        }
    }
}

#[test]
fn ring_sweep_matches_all_pairs_across_the_cutoff() {
    use fixed::Fx;
    fn reference(r: &[Vec2Fx]) -> bool {
        let n = r.len();
        (0..n).all(|i| {
            let (a, b, c) = (r[i], r[(i + 1) % n], r[(i + 2) % n]);
            a != b
                && (orient(a, b, c) != 0 || on_segment(a, c, b))
                && (i + 2..n)
                    .all(|j| (j + 1) % n == i || !segments_meet(a, b, r[j], r[(j + 1) % n]))
        })
    }
    for n in [63, 64, 65, 257] {
        let mut ring: Vec<_> = (0..n).map(|i| Vec2Fx::new(Fx(i * i), Fx(i))).collect();
        for _ in 0..4 {
            let mut cases = vec![ring.clone(); 5];
            cases[1].swap(1, 2);
            cases[2].swap(26, 27);
            cases[3][32] = ring[8];
            cases[4][21] = ring[20];
            for r in cases {
                assert_eq!(geom::ring_is_simple(&r), reference(&r));
            }
            ring.rotate_left(17);
            for p in &mut ring {
                std::mem::swap(&mut p.x, &mut p.y);
            }
        }
    }
}

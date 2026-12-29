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

use fixed::{Fx, WorldPos};
use world::{IsoBox, IsoGrid, iso_depth_order};

// Unit tile height, width two and one unit per elevation step.
#[test]
fn depth_order_matches_all_pairs_including_touching_edges_and_points() {
    let grid = IsoGrid::new(Fx::from_int(2), Fx::ONE);
    let p = |x, y| WorldPos::from_units(Fx::from_int(x), Fx::from_int(y));
    let mut boxes = Vec::new();
    let mut limits = Vec::new();
    for i in 0..75 {
        let k = i * 31 % 75;
        let (x, y, z) = (k % 5 - 2, k / 5 % 5 - 2, k / 25);
        let size = i % 3;
        let h = i % 2;
        boxes.push(IsoBox::new(
            p(x, y),
            p(x + size, y + size),
            Fx::from_int(z),
            Fx::from_int(h),
        ));
        limits.push(([x, y, z], [x + size, y + size, z + h]));
    }
    let bounds = |i: usize| {
        let ([x, y, z], [u, v, w]) = limits[i];
        [x - v, u - y, 2 * z - u - v, 2 * w - x - y]
    };
    let behind = |i: usize, j: usize| (0..3).any(|a| limits[i].1[a] <= limits[j].0[a]);
    let mut remaining = (0..boxes.len()).collect::<Vec<_>>();
    let key = |&i: &usize| {
        let ([x, y, z], [u, v, _]) = limits[i];
        (x + y + u + v, z, i)
    };
    let mut expected = Vec::new();
    while !remaining.is_empty() {
        let next = *remaining
            .iter()
            .filter(|&&i| {
                !remaining.iter().any(|&j| {
                    let (a, b) = (bounds(i), bounds(j));
                    a[0] <= b[1]
                        && b[0] <= a[1]
                        && a[2] <= b[3]
                        && b[2] <= a[3]
                        && behind(j, i)
                        && !behind(i, j)
                })
            })
            .min_by_key(|i| key(i))
            .or_else(|| remaining.iter().min_by_key(|i| key(i)))
            .unwrap();
        remaining.retain(|&i| i != next);
        expected.push(next);
    }
    assert_eq!(iso_depth_order(grid, &boxes), expected);
}

use nav::{
    Triangulation,
    geom::{Point, cross, polygon_area2},
    merge_triangles,
};
// Reference from the original all-pairs merge.
fn combine(vertices: &[Point], i: &[u32], j: &[u32]) -> Option<Vec<u32>> {
    let mut best: Option<(usize, usize, usize)> = None;
    let limit = i.len().min(j.len());
    for length in 1..limit {
        for p in 0..i.len() {
            for q in 0..j.len() {
                let matches =
                    (0..=length).all(|t| j[(q + t) % j.len()] == i[(p + length - t) % i.len()]);
                if matches && best.is_none_or(|(old, _, _)| length > old) {
                    best = Some((length, p, q));
                }
            }
        }
    }
    let (length, p, q) = best?;
    let a = i[p];
    let b = i[(p + length) % i.len()];
    let mut path = Vec::with_capacity(i.len() + j.len() - length - 1);
    path.push(a);
    let a_in_j = (q + length) % j.len();
    let mut n = (a_in_j + 1) % j.len();
    while j[n] != b {
        path.push(j[n]);
        n = (n + 1) % j.len();
        if n == a_in_j {
            return None;
        }
    }
    path.push(b);
    let b_in_i = (p + length) % i.len();
    let mut m = (b_in_i + 1) % i.len();
    while i[m] != a {
        path.push(i[m]);
        m = (m + 1) % i.len();
        if m == b_in_i {
            return None;
        }
    }
    if path.len() < 4 || contains_duplicate(&path) {
        return None;
    }
    let points: Vec<Point> = path.iter().map(|&v| vertices[v as usize]).collect();
    if polygon_area2(&points) <= 0 {
        return None;
    }
    for k in 0..points.len() {
        if cross(
            points[(k + points.len() - 1) % points.len()],
            points[k],
            points[(k + 1) % points.len()],
        ) < 0
        {
            return None;
        }
    }
    Some(path)
}

fn contains_duplicate(path: &[u32]) -> bool {
    path.iter()
        .enumerate()
        .any(|(i, &a)| path[i + 1..].contains(&a))
}
#[test]
fn indexed_merging_matches_greedy_ring_order() {
    use fixed::Fx;
    let vertices: Vec<_> = (0..36)
        .map(|i| Point::new(Fx::from_int(i % 6), Fx::from_int(i / 6)))
        .collect();
    for seed in 0..32 {
        let mut rings: Vec<_> = (0..25)
            .filter(|i| (i + seed) % 7 != 1)
            .flat_map(|i| {
                let k = i + i / 5;
                [vec![k, k + 1, k + 6], vec![k + 1, k + 7, k + 6]]
            })
            .collect();
        for i in 0..rings.len() {
            let j = (i * 17 + seed as usize) % rings.len();
            rings.swap(i, j);
        }
        check_order(&vertices, rings);
    }
}

#[test]
fn shared_runs_across_rotated_ring_starts_match_exhaustive_search() {
    use fixed::Fx;
    // Adjacent strips merge along a boundary of several collinear edges.
    let vertices: Vec<_> = (0..27)
        .map(|i| Point::new(Fx::from_int(i % 9), Fx::from_int(i / 9)))
        .collect();
    for rotation in 0..3 {
        let mut rings: Vec<_> = (0..16)
            .flat_map(|i| {
                let k = i + i / 8;
                [vec![k, k + 1, k + 9], vec![k + 1, k + 10, k + 9]]
            })
            .collect();
        for (i, r) in rings.iter_mut().enumerate() {
            r.rotate_left((i + rotation) % 3);
        }
        check_order(&vertices, rings);
    }
}

fn check_order(vertices: &[Point], mut rings: Vec<Vec<u32>>) {
    let actual = merge_triangles(Triangulation {
        vertices: vertices.to_vec(),
        triangles: rings.iter().map(|r| [r[0], r[1], r[2]]).collect(),
    })
    .polygons
    .into_iter()
    .map(|p| p.vertices)
    .collect::<Vec<_>>();
    'merge: loop {
        for i in 0..rings.len() {
            for j in (i + 1)..rings.len() {
                if let Some(ring) = combine(vertices, &rings[i], &rings[j]) {
                    rings[i] = ring;
                    rings.remove(j);
                    continue 'merge;
                }
            }
        }
        break;
    }

    assert_eq!(actual, rings);
}

use fixed::Fx;
use nav::{NavMesh, closest_on_segment, geom::Point};
#[test]
fn nearest_matches_all_polygons_across_gaps_and_ties() {
    let p = |x, y| Point::new(Fx(x), Fx(y));
    let mut m = NavMesh {
        vertices: vec![],
        polygons: vec![],
        portals: vec![],
    };
    for x in [20, 0, -20] {
        let i = m.vertices.len() as u32;
        m.vertices.extend([p(x, 0), p(x + 10, 0), p(x, 10)]);
        m.polygons.push(nav::NavPolygon {
            vertices: vec![i, i + 1, i + 2],
            neighbors: vec![None; 3],
        });
    }
    for x in -32..33 {
        for y in -6..16 {
            let q = p(x, y);
            let expected = if m.locate(q).is_some() {
                Some(q)
            } else {
                m.polygons
                    .iter()
                    .flat_map(|poly| {
                        let ids = &poly.vertices;
                        ids.iter().zip(ids.iter().cycle().skip(1))
                    })
                    .map(|(&a, &b)| {
                        closest_on_segment(m.vertices[a as usize], m.vertices[b as usize], q)
                    })
                    .min_by_key(|v| v.sub(q).length_sq_raw())
            };
            assert_eq!(m.nearest_point(q), expected);
        }
    }
}

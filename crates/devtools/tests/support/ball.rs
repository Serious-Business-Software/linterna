//! A ball to pack.

use std::collections::BTreeMap;

pub type Mesh = (Vec<[f32; 3]>, Vec<[u32; 3]>);

/// A closed ball with `12 * n * n` triangles and no doubled vertices. `bumps` is how rough it is.
pub fn ball(n: i32, bumps: f32) -> Mesh {
    let mut known = BTreeMap::new();
    let (mut positions, mut tris) = (Vec::new(), Vec::new());
    let mut vertex = |at: [i32; 3]| {
        *known.entry(at).or_insert_with(|| {
            let [x, y, z] = at.map(|v| v as f32 / n as f32 * 2.0 - 1.0);
            let wave = (x * 9.0).sin() * (y * 11.0).cos() * (z * 7.0).sin();
            let r = (1.0 + bumps * wave) / (x * x + y * y + z * z).sqrt();
            positions.push([x * r, y * r, z * r]);
            positions.len() as u32 - 1
        })
    };
    for axis in 0..3 {
        for far in [false, true] {
            for (i, j) in (0..n * n).map(|c| (c % n, c / n)) {
                let mut corner = |di: i32, dj: i32| {
                    let mut at = [0; 3];
                    at[axis] = if far { n } else { 0 };
                    at[(axis + 1) % 3] = i + di;
                    at[(axis + 2) % 3] = j + dj;
                    vertex(at)
                };
                let [a, b, c, d] = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
                let quad = [[a, b, c], [a, c, d]];
                tris.extend(quad.map(|[a, b, c]| if far { [a, b, c] } else { [a, c, b] }));
            }
        }
    }
    (positions, tris)
}

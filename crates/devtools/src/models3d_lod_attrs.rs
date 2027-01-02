//! How far a collapse moves vertex colours and texture coordinates, as Hoppe's attribute quadrics.
//!
//! Over each triangle an attribute is a linear function of position. A collapse `u -> v` is judged by how far those
//! functions, for every triangle merged into `u` and `v` so far, are from `v`'s own values at `v`. An even gradient
//! costs nothing; a painted edge or a bend in the mapping does. Only basic `f64` operations and `sqrt` are used, so
//! every platform gets the same result.

use crate::models3d_qem::{Quadric, add_quadric, dot3, eval_quadric, tri_cross};

/// The largest typical change to a colour channel, of 1.
const MAX_COLOR_SHIFT: f64 = 0.1;
/// The furthest a texture may slide over the surface, as a share of the part's radius.
pub(crate) const MAX_UV_SHIFT: f64 = 0.02;

/// The attribute error of every vertex, scaled so that 1 is the most a collapse may cost.
pub(crate) struct AttrQuadrics {
    /// Channels that vary, for one vertex after another.
    values: Vec<f64>,
    channels: usize,
    /// For each vertex: the sum of squared gradients, and how many triangles it has.
    squares: Vec<(Quadric, f64)>,
    /// For each vertex and channel: the sum of the gradients.
    linear: Vec<[f64; 4]>,
}

impl AttrQuadrics {
    /// `None` when `attrs` is empty or the same everywhere.
    pub fn new(
        pos: &[[f64; 3]],
        tris: &[[u32; 3]],
        attrs: &[[f32; 8]],
        radius: f64,
    ) -> Option<Self> {
        assert!(
            attrs.is_empty() || attrs.len() == pos.len(),
            "attrs length mismatch"
        );
        Self::with(pos, tris, attrs, &varying(pos, tris, attrs), &[], radius)
    }

    /// As [`Self::new`], for a piece of a part that has these `channels`. `lengths` are more values to keep for every
    /// vertex, in the units of the surface, or empty.
    pub fn with(
        pos: &[[f64; 3]],
        tris: &[[u32; 3]],
        attrs: &[[f32; 8]],
        channels: &[Channel],
        lengths: &[[f64; 4]],
        radius: f64,
    ) -> Option<Self> {
        let scales: Vec<(usize, f64)> = channels
            .iter()
            .map(|&(k, units)| match units {
                None => (k, 1.0 / MAX_COLOR_SHIFT),
                Some(units) => (k, units / (MAX_UV_SHIFT * radius)),
            })
            .filter(|(_, scale)| scale.is_finite())
            .collect();
        let channels = scales.len() + if lengths.is_empty() { 0 } else { 4 };
        let unit = 1.0 / (MAX_UV_SHIFT * radius);
        if channels == 0 {
            return None;
        }
        let mut out = Self {
            values: attrs
                .iter()
                .enumerate()
                .flat_map(|(v, a)| {
                    let looks = scales.iter().map(|&(k, s)| f64::from(a[k]) * s);
                    looks.chain(lengths.get(v).into_iter().flatten().map(|l| l * unit))
                })
                .collect(),
            channels,
            squares: vec![([0.0; 10], 0.0); pos.len()],
            linear: vec![[0.0; 4]; pos.len() * channels],
        };
        for &t in tris {
            out.add_triangle(pos, t);
        }
        Some(out)
    }

    fn add_triangle(&mut self, pos: &[[f64; 3]], t: [u32; 3]) {
        let n = tri_cross(pos, t);
        let nn = dot3(n, n);
        if nn <= 1e-36 {
            return;
        }
        let [a, b, c] = t.map(|i| i as usize);
        let minus = |x: [f64; 3], y: [f64; 3]| [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
        let (e1, e2) = (minus(pos[b], pos[a]), minus(pos[c], pos[a]));
        let (g1, g2) = (cross(e2, n), cross(n, e1));
        let mut square = [0.0; 10];
        for k in 0..self.channels {
            let s = |v: usize| self.values[v * self.channels + k];
            let (s0, d1, d2) = (s(a), s(b) - s(a), s(c) - s(a));
            let [x, y, z] = [0, 1, 2].map(|i| (d1 * g1[i] + d2 * g2[i]) / nn);
            let d = s0 - dot3([x, y, z], pos[a]);
            let sq = [
                x * x,
                x * y,
                x * z,
                x * d,
                y * y,
                y * z,
                y * d,
                z * z,
                z * d,
                d * d,
            ];
            square = add_quadric(square, sq);
            for v in [a, b, c] {
                let sum = &mut self.linear[v * self.channels + k];
                *sum = std::array::from_fn(|i| sum[i] + [x, y, z, d][i]);
            }
        }
        for v in [a, b, c] {
            let (q, count) = self.squares[v];
            self.squares[v] = (add_quadric(q, square), count + 1.0);
        }
    }

    /// The cost of moving `u` onto `v`, which is at `at`. More than 1 is too much.
    pub fn error(&self, u: usize, v: usize, at: [f64; 3]) -> f64 {
        let ((qu, nu), (qv, nv)) = (self.squares[u], self.squares[v]);
        let mut err = eval_quadric(add_quadric(qu, qv), at);
        for k in 0..self.channels {
            let s = self.values[v * self.channels + k];
            let (lu, lv) = (
                self.linear[u * self.channels + k],
                self.linear[v * self.channels + k],
            );
            let l: [f64; 4] = std::array::from_fn(|i| lu[i] + lv[i]);
            err += s * ((nu + nv) * s - 2.0 * (dot3([l[0], l[1], l[2]], at) + l[3]));
        }
        // The average over the triangles: on a curved part the sum grows with every merge.
        err /= (nu + nv).max(1.0);
        // Rounding alone must not reorder the collapses of an even gradient.
        if err > 1e-6 { err } else { 0.0 }
    }

    /// Adds what `u` stood for to `v`.
    pub fn merge(&mut self, u: usize, v: usize) {
        let ((qu, nu), (qv, nv)) = (self.squares[u], self.squares[v]);
        self.squares[v] = (add_quadric(qu, qv), nu + nv);
        for k in 0..self.channels {
            let from = self.linear[u * self.channels + k];
            let to = &mut self.linear[v * self.channels + k];
            *to = std::array::from_fn(|i| to[i] + from[i]);
        }
    }
}

/// One of the eight values of a vertex: a colour, or a texture coordinate with the average length on the surface of one
/// unit of it.
pub(crate) type Channel = (usize, Option<f64>);

/// The values that are not the same everywhere.
pub(crate) fn varying(pos: &[[f64; 3]], tris: &[[u32; 3]], attrs: &[[f32; 8]]) -> Vec<Channel> {
    let Some(first) = attrs.first() else {
        return Vec::new();
    };
    (0..8)
        .filter(|&k| attrs.iter().any(|a| a[k] != first[k]))
        .filter_map(|k| match k {
            0..4 => Some((k, None)),
            _ => Some((k, Some(units_per_uv(pos, tris, attrs, k & !1)?))),
        })
        .collect()
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The average length on the surface of one unit of the texture coordinate at `attrs[..][k..k + 2]`, or `None` when it
/// covers no area.
fn units_per_uv(pos: &[[f64; 3]], tris: &[[u32; 3]], attrs: &[[f32; 8]], k: usize) -> Option<f64> {
    let (mut surface, mut texture) = (0.0f64, 0.0f64);
    for &t in tris {
        let n = tri_cross(pos, t);
        surface += dot3(n, n).sqrt();
        let [a, b, c] = t.map(|i| {
            let v = attrs[i as usize];
            [f64::from(v[k]), f64::from(v[k + 1])]
        });
        texture += ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
    }
    (texture > 1e-18).then(|| (surface / texture).sqrt())
}

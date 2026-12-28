//! How far a simpler piece of a surface is from the piece it was made from: in place, and in how it looks.

use crate::models3d_lod_attrs::Channel;
use crate::models3d_qem::{dot3, sort3, tri_cross};
use std::collections::BTreeSet;

/// How much a normal that is off by its own length counts, where a full change of a colour counts as 1.
const NORMAL_SHARE: f64 = 0.2;

/// The vertices of a piece.
pub(crate) struct Piece<'a> {
    pub pos: &'a [[f64; 3]],
    pub normals: &'a [[f32; 3]],
    pub attrs: &'a [[f32; 8]],
    pub channels: &'a [Channel],
}

fn minus(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The shares of a triangle's corners in its point nearest to `p` (Ericson, Real-Time Collision Detection, 5.1.5).
pub(crate) fn nearest(p: [f64; 3], [a, b, c]: [[f64; 3]; 3]) -> [f64; 3] {
    let (ab, ac, ap) = (minus(b, a), minus(c, a), minus(p, a));
    let (d1, d2) = (dot3(ab, ap), dot3(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = minus(p, b);
    let (d3, d4) = (dot3(ab, bp), dot3(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = minus(p, c);
    let (d5, d6) = (dot3(ab, cp), dot3(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let sum = va + vb + vc;
    [va / sum, vb / sum, vc / sum]
}

/// Triangles to find the nearest point of, each with the box around it.
struct Surface<'a> {
    piece: &'a Piece<'a>,
    tris: Vec<([u32; 3], [[f64; 3]; 2])>,
}

impl<'a> Surface<'a> {
    fn new(piece: &'a Piece<'a>, tris: &[[u32; 3]]) -> Self {
        let around = |t: &[u32; 3]| {
            let at = t.map(|v| piece.pos[v as usize]);
            let end =
                |f: fn(f64, f64) -> f64| [0, 1, 2].map(|k| f(f(at[0][k], at[1][k]), at[2][k]));
            (*t, [end(f64::min), end(f64::max)])
        };
        Surface {
            piece,
            tris: tris.iter().map(around).collect(),
        }
    }

    /// The least of `cost(square of the distance, triangle, shares of its corners)` over the triangles, where a cost is
    /// never less than the distance. `last` is the triangle that won for a point nearby.
    fn least(
        &self,
        p: [f64; 3],
        last: &mut usize,
        cost: impl Fn(f64, [u32; 3], [f64; 3]) -> f64,
    ) -> f64 {
        let mut best = f64::INFINITY;
        let first = *last;
        for i in std::iter::once(first).chain(0..self.tris.len()) {
            let Some((t, [low, high])) = self.tris.get(i) else {
                continue;
            };
            let out = [0, 1, 2].map(|k| (low[k] - p[k]).max(p[k] - high[k]).max(0.0));
            if dot3(out, out) >= best * best {
                continue;
            }
            let corners = t.map(|v| self.piece.pos[v as usize]);
            let shares = nearest(p, corners);
            let there = [0, 1, 2].map(|k| (0..3).map(|c| corners[c][k] * shares[c]).sum::<f64>());
            let off = minus(p, there);
            let found = cost(dot3(off, off), *t, shares);
            if found < best {
                (best, *last) = (found, i);
            }
        }
        best
    }

    fn distance(&self, p: [f64; 3], last: &mut usize) -> f64 {
        self.least(p, last, |square, _, _| square.sqrt())
    }
}

impl Piece<'_> {
    /// What it costs to show the vertex `v` as the point of `t` with these `shares`: a slide of a texture as its length on
    /// the surface, and another colour or slope as the size of the triangle that shows it, by how much it differs.
    fn change(&self, v: usize, t: [u32; 3], shares: [f64; 3]) -> f64 {
        let mix =
            |f: &dyn Fn(usize) -> f64| (0..3).map(|c| f(t[c] as usize) * shares[c]).sum::<f64>();
        let normal = [0, 1, 2].map(|k| mix(&|v| f64::from(self.normals[v][k])));
        let long = dot3(normal, normal).sqrt().max(1e-12);
        let off = [0, 1, 2].map(|k| normal[k] / long - f64::from(self.normals[v][k]));
        let mut look = dot3(off, off).sqrt() * NORMAL_SHARE;
        let mut slide = [0.0f64; 2];
        for &(k, units) in self.channels {
            let off = (mix(&|v| f64::from(self.attrs[v][k])) - f64::from(self.attrs[v][k])).abs();
            match units {
                None => look = look.max(off),
                Some(units) => slide[k / 2 - 2] += (off * units) * (off * units),
            }
        }
        let n = tri_cross(self.pos, t);
        let size = dot3(n, n).sqrt().sqrt();
        (look.min(1.0) * size).max(slide[0].max(slide[1]).sqrt())
    }

    /// The largest distance between the surfaces of `old` and `new`, or the largest change of look if that is more.
    pub fn error(&self, old: &[[u32; 3]], new: &[[u32; 3]]) -> f64 {
        let kept: BTreeSet<[u32; 3]> = new.iter().map(|&t| sort3(t)).collect();
        let was: BTreeSet<[u32; 3]> = old.iter().map(|&t| sort3(t)).collect();
        let used: BTreeSet<u32> = new.iter().flatten().copied().collect();
        let [before, after] = [old, new].map(|tris| Surface::new(self, tris));
        let between = |t: &[u32; 3], shares: [f64; 3]| {
            [0, 1, 2].map(|k| {
                (0..3)
                    .map(|c| self.pos[t[c] as usize][k] * shares[c])
                    .sum::<f64>()
            })
        };
        const THIRD: f64 = 1.0 / 3.0;
        let samples = [
            [0.5, 0.5, 0.0],
            [0.0, 0.5, 0.5],
            [0.5, 0.0, 0.5],
            [THIRD; 3],
        ];
        let (mut worst, mut last) = (0.0f64, 0);
        for t in old.iter().filter(|&&t| !kept.contains(&sort3(t))) {
            for s in samples {
                worst = worst.max(after.distance(between(t, s), &mut last));
            }
        }
        let gone: BTreeSet<u32> = old.iter().flatten().copied().collect();
        for &v in gone.difference(&used) {
            let v = v as usize;
            let cost = |square: f64, t, shares| square.sqrt().max(self.change(v, t, shares));
            worst = worst.max(after.least(self.pos[v], &mut last, cost));
        }
        last = 0;
        for t in new.iter().filter(|&&t| !was.contains(&sort3(t))) {
            for s in samples {
                worst = worst.max(before.distance(between(t, s), &mut last));
            }
        }
        worst
    }
}

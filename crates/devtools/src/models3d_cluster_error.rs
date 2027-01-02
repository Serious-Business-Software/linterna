//! How far a simpler piece of a surface is from the piece it was made from: in place, and in how it looks.

use crate::models3d_bend::Bend;
use crate::models3d_lod_attrs::Channel;
use crate::models3d_qem::{dot3, sort3, tri_cross};
use rayon::prelude::*;
use std::collections::BTreeSet;

/// How much a normal that is off by its own length counts, where a full change of a colour counts as 1.
const NORMAL_SHARE: f64 = 0.2;

/// The vertices of a piece.
pub(crate) struct Piece<'a> {
    pub pos: &'a [[f64; 3]],
    pub normals: &'a [[f32; 3]],
    pub attrs: &'a [[f32; 8]],
    pub channels: &'a [Channel],
    /// The bones that the vertices follow.
    pub bend: Option<&'a Bend>,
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

/// The low and the high corner of a box.
type Around = [[f64; 3]; 2];

/// Triangles to find the nearest point of, each with the box around it.
struct Surface<'a> {
    piece: &'a Piece<'a>,
    /// In an order in which each half of a range of more than `FEW` lies to one side of the other.
    tris: Vec<([u32; 3], Around)>,
    /// The box around each such range: the whole, then the halves of range `i` at `2 * i + 1` and `2 * i + 2`.
    halves: Vec<Around>,
}

/// So many triangles or vertices are measured after one another.
const MANY: usize = 1_024;
/// So many triangles are looked at one by one.
const FEW: usize = 8;

/// The square of the distance from `p` to a box.
fn outside(p: [f64; 3], [low, high]: &Around) -> f64 {
    let out = [0, 1, 2].map(|k| (low[k] - p[k]).max(p[k] - high[k]).max(0.0));
    dot3(out, out)
}

/// Puts the triangles of range `i` in order and finds its box and those of its halves.
fn halve(tris: &mut [([u32; 3], Around)], i: usize, halves: &mut Vec<Around>) {
    let mut all = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
    for (_, [low, high]) in tris.iter() {
        all[0] = [0, 1, 2].map(|k| all[0][k].min(low[k]));
        all[1] = [0, 1, 2].map(|k| all[1][k].max(high[k]));
    }
    if halves.len() <= i {
        halves.resize(i + 1, all);
    }
    halves[i] = all;
    if tris.len() > FEW {
        let long = minus(all[1], all[0]);
        let k = (0..3).fold(0, |a, b| if long[b] > long[a] { b } else { a });
        let middle = |t: &([u32; 3], Around)| t.1[0][k] + t.1[1][k];
        let half = tris.len() / 2;
        tris.select_nth_unstable_by(half, |a, b| {
            middle(a).total_cmp(&middle(b)).then(a.0.cmp(&b.0))
        });
        let (a, b) = tris.split_at_mut(half);
        halve(a, 2 * i + 1, halves);
        halve(b, 2 * i + 2, halves);
    }
}

impl<'a> Surface<'a> {
    fn new(piece: &'a Piece<'a>, tris: &[[u32; 3]]) -> Self {
        let around = |t: &[u32; 3]| {
            let at = t.map(|v| piece.pos[v as usize]);
            let end =
                |f: fn(f64, f64) -> f64| [0, 1, 2].map(|k| f(f(at[0][k], at[1][k]), at[2][k]));
            (*t, [end(f64::min), end(f64::max)])
        };
        let (mut tris, mut halves) = (tris.iter().map(around).collect::<Vec<_>>(), Vec::new());
        halve(&mut tris, 0, &mut halves);
        Surface {
            piece,
            tris,
            halves,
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
        let mut look = |i: usize, best: &mut f64| {
            let Some((t, around)) = self.tris.get(i) else {
                return;
            };
            if outside(p, around) >= *best * *best {
                return;
            }
            let corners = t.map(|v| self.piece.pos[v as usize]);
            let shares = nearest(p, corners);
            let there = [0, 1, 2].map(|k| (0..3).map(|c| corners[c][k] * shares[c]).sum::<f64>());
            let off = minus(p, there);
            let found = cost(dot3(off, off), *t, shares);
            if found < *best {
                (*best, *last) = (found, i);
            }
        };
        look(first, &mut best);
        // Ranges that are left to look at: the number of each, and where it starts and ends.
        let mut left = vec![(0, 0, self.tris.len())];
        while let Some((i, from, to)) = left.pop() {
            if outside(p, &self.halves[i]) >= best * best {
                continue;
            }
            if to - from <= FEW {
                (from..to).for_each(|t| look(t, &mut best));
                continue;
            }
            let half = from + (to - from) / 2;
            let mut next = [(2 * i + 1, from, half), (2 * i + 2, half, to)];
            // The nearer half is looked at first.
            if outside(p, &self.halves[next[0].0]) < outside(p, &self.halves[next[1].0]) {
                next.reverse();
            }
            left.extend(next);
        }
        best
    }

    fn distance(&self, p: [f64; 3], last: &mut usize) -> f64 {
        self.least(p, last, |square, _, _| square.sqrt())
    }
}

impl Piece<'_> {
    /// What it costs to show the vertex `v` as the point of `t` with these `shares`, which is `far` from it: a slide of a
    /// texture as its length on the surface, another colour or slope as the size of the triangle that shows it, by how
    /// much it differs, and other bones as how much further they can pull it.
    fn change(&self, v: usize, t: [u32; 3], shares: [f64; 3], far: f64) -> f64 {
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
        let pulled = self.bend.map_or(0.0, |b| b.apart(self.pos, v, t, shares));
        let still = (look.min(1.0) * size).max(slide[0].max(slide[1]).sqrt());
        still.max(far + pulled)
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
        let gone: BTreeSet<u32> = old.iter().flatten().copied().collect();
        let gone: Vec<u32> = gone.difference(&used).copied().collect();
        let between_all = |surface: &Surface<'_>, tris: &[[u32; 3]], same: &BTreeSet<[u32; 3]>| {
            let worst = tris.par_chunks(MANY).map(|tris| {
                let (mut worst, mut last) = (0.0f64, 0);
                for t in tris.iter().filter(|&&t| !same.contains(&sort3(t))) {
                    for s in samples {
                        worst = worst.max(surface.distance(between(t, s), &mut last));
                    }
                }
                worst
            });
            worst.reduce(|| 0.0, f64::max)
        };
        let corners = gone.par_chunks(MANY).map(|gone| {
            let (mut worst, mut last) = (0.0f64, 0);
            for v in gone.iter().map(|&v| v as usize) {
                let cost = |square: f64, t, shares| self.change(v, t, shares, square.sqrt());
                worst = worst.max(after.least(self.pos[v], &mut last, cost));
            }
            worst
        });
        let corners = corners.reduce(|| 0.0, f64::max);
        corners
            .max(between_all(&after, old, &kept))
            .max(between_all(&before, new, &was))
    }
}

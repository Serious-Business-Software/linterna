//! The skin of a [`Blob3`] as triangles, made again for every picture in which its shapes changed.
//!
//! It works as the surface of ground does, with a point in every cell of a grid that the surface passes through and a
//! square around every side of a cell that crosses it. It is for the eye alone, so it is made of plain floats. Each
//! point is then moved onto the surface, so that the skin does not shiver as the grid slides over it.

use super::{BlobShape3d, Part, mix};
use crate::view3d::Box3;
use game::d3::Blob3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlobMesh3d {
    /// In metres from the middle of the blob.
    pub points: Vec<[f32; 3]>,
    /// One for each point, one long, pointing out.
    pub normals: Vec<[f32; 3]>,
    /// One for each point.
    pub materials: Vec<u8>,
    /// Places in `points`, counterclockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
}

/// How far a place is from the surface, which way that grows, and the material there.
type Sample = (f32, [f32; 3], u8);

/// Groups of this many cells a side are passed over at once.
const GROUP: usize = 4;
/// The corners of the cells of a group.
const ROOM: usize = (GROUP + 1).pow(3);
const NONE: u32 = u32::MAX;

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Part {
    /// The way from the nearest place on the line of the part.
    fn way(&self, p: [f32; 3]) -> [f32; 3] {
        let q = [0, 1, 2].map(|k| p[k] - self.from[k]);
        let long = dot(self.along, self.along);
        let t = if long > 0.0 {
            (dot(q, self.along) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        [0, 1, 2].map(|k| q[k] - self.along[k] * t)
    }

    fn distance(&self, p: [f32; 3]) -> f32 {
        let way = self.way(p);
        dot(way, way).sqrt() - self.radius
    }

    /// Joins the distances of many places at once, given by their coordinates along each axis, so that a processor can
    /// work on several in one step.
    fn join(&self, places: &[[f32; ROOM]; 3], blend: f32, all: &mut [f32]) {
        let ([fx, fy, fz], [ax, ay, az]) = (self.from, self.along);
        let long = dot(self.along, self.along);
        let per = if long > 0.0 { 1.0 / long } else { 0.0 };
        let dip = if blend > 0.0 { 0.25 / blend } else { 0.0 };
        let [xs, ys, zs] = places;
        for (((all, x), y), z) in all.iter_mut().zip(xs).zip(ys).zip(zs) {
            let (x, y, z) = (x - fx, y - fy, z - fz);
            let t = ((x * ax + y * ay + z * az) * per).clamp(0.0, 1.0);
            let (x, y, z) = (x - ax * t, y - ay * t, z - az * t);
            let d = (x * x + y * y + z * z).sqrt() - self.radius;
            let near = (blend - (*all - d).abs()).max(0.0);
            *all = all.min(d) - near * near * dip;
        }
    }
}

/// The smaller of two distances, and less where they are nearly the same.
fn melt(a: f32, b: f32, blend: f32) -> f32 {
    let near = blend - (a - b).abs();
    if near > 0.0 {
        a.min(b) - near * near / (4.0 * blend)
    } else {
        a.min(b)
    }
}

/// Everything about one place.
fn sample(parts: &[Part], blend: f32, p: [f32; 3]) -> Sample {
    let mut all: Sample = (f32::MAX, [0.0; 3], 0);
    for part in parts {
        let way = part.way(p);
        let long = dot(way, way).sqrt();
        let slope = way.map(|v| if long > 0.0 { v / long } else { 0.0 });
        let one = (long - part.radius, slope, part.material);
        let (less, more) = if one.0 < all.0 {
            (one, all)
        } else {
            (all, one)
        };
        let near = blend - (more.0 - less.0);
        all = if near > 0.0 {
            let share = near / (2.0 * blend);
            (
                less.0 - near * share * 0.5,
                mix(less.1, more.1, share),
                less.2,
            )
        } else {
            less
        };
    }
    all
}

impl BlobShape3d {
    /// The skin, from a grid with `cells` along the longest side of the box around the blob.
    pub fn mesh(&self, cells: u32) -> BlobMesh3d {
        let mut out = BlobMesh3d::default();
        let Some(Box3 { middle, half }) = self.around() else {
            return out;
        };
        let cells = cells.max(4);
        let cell = 2.0 * half[0].max(half[1]).max(half[2]) / cells as f32;
        if !(cell > 0.0 && cell.is_finite()) {
            return out;
        }
        // A layer of air all around, and whole groups.
        let count = half.map(|h| ((2.0 * h / cell).ceil() as usize + 2).div_ceil(GROUP) * GROUP);
        let low = [0, 1, 2].map(|k| middle[k] - 0.5 * cell * count[k] as f32);
        let place = |at: [usize; 3]| [0, 1, 2].map(|k| low[k] + at[k] as f32 * cell);
        let [sx, sy, sz] = count.map(|n| n + 1);
        let index = |[x, y, z]: [usize; 3]| x + sx * (y + sy * z);
        let mut samples = vec![1.0_f32; sx * sy * sz];

        // The groups that the surface can reach. The cells of the others and their neighbours lie on one side of it.
        let groups = count.map(|n| n / GROUP);
        let (reach, half) = (4.5 * cell, 3.5 * cell);
        // Where each group begins, and its share of `near`: only the parts that can matter there. What is farther than
        // the nearest by twice the blend changes nothing.
        let (mut open, mut near) = (Vec::new(), Vec::<Part>::new());
        for i in 0..groups.iter().product() {
            let group = [
                i % groups[0],
                i / groups[0] % groups[1],
                i / groups[0] / groups[1],
            ];
            let first = group.map(|g| g * GROUP);
            let centre = place(first.map(|c| c + GROUP / 2));
            let far: [f32; Blob3::MOST_PARTS] = core::array::from_fn(|i| {
                self.parts.get(i).map_or(f32::MAX, |p| p.distance(centre))
            });
            let nearest = far.iter().copied().fold(f32::MAX, f32::min);
            let parts = far[..self.parts.len()].iter();
            let least = parts.fold(f32::MAX, |d, part| melt(d, *part, self.blend));
            // The corners after the last cell belong to no other group.
            let last = [0, 1, 2].map(|k| GROUP + usize::from(group[k] + 1 == groups[k]));
            let (mut places, mut d) = ([[0.0; ROOM]; 3], [least; ROOM]);
            let rows = (0..last[2]).flat_map(|z| (0..last[1]).map(move |y| (y, z)));
            if least.abs() <= reach {
                let begin = near.len();
                let most = nearest + 2.0 * half + 2.5 * self.blend;
                let parts = self.parts.iter().zip(far);
                near.extend(parts.filter(|(_, d)| *d <= most).map(|(part, _)| *part));
                open.push((first, begin..near.len()));
                let all = rows
                    .clone()
                    .flat_map(|(y, z)| (0..last[0]).map(move |x| [x, y, z]));
                for (i, at) in all.enumerate() {
                    let p = place([0, 1, 2].map(|k| first[k] + at[k]));
                    (0..3).for_each(|k| places[k][i] = p[k]);
                }
                d = [f32::MAX; ROOM];
                let d = &mut d[..last.iter().product()];
                near[begin..]
                    .iter()
                    .for_each(|part| part.join(&places, self.blend, d));
            }
            for ((y, z), row) in rows.zip(d.chunks_exact(last[0])) {
                let to = index([first[0], first[1] + y, first[2] + z]);
                samples[to..to + last[0]].copy_from_slice(row);
            }
        }

        let steps = [1, sx, sx * sy];
        let mut points = vec![NONE; samples.len()];
        for (first, parts) in &open {
            for i in 0..GROUP * GROUP * GROUP {
                let at = [i % GROUP, i / GROUP % GROUP, i / GROUP / GROUP];
                let at = [0, 1, 2].map(|k| first[k] + at[k]);
                let corner = |i: usize| (0..3).map(|k| (i >> k & 1) * steps[k]).sum::<usize>();
                let d = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| samples[index(at) + corner(i)]);
                if let Some(along) = middle_of_crossings(d) {
                    points[index(at)] = out.points.len() as u32;
                    let p = place(at);
                    let p = [0, 1, 2].map(|k| p[k] + along[k] * cell);
                    let sample = sample(&near[parts.clone()], self.blend, p);
                    out.point(p, sample, 0.5 * cell);
                }
            }
        }
        for (first, _) in &open {
            for i in 0..GROUP * GROUP * GROUP {
                let at = [i % GROUP, i / GROUP % GROUP, i / GROUP / GROUP];
                let at = index([0, 1, 2].map(|k| first[k] + at[k]));
                let solid = samples[at] < 0.0;
                for axis in 0..3 {
                    if solid == (samples[at + steps[axis]] < 0.0) {
                        continue;
                    }
                    let (u, v) = (steps[(axis + 1) % 3], steps[(axis + 2) % 3]);
                    // There is air on all sides of the grid, so the four cells exist.
                    let [a, b, c, d] = [at, at - u, at - u - v, at - v].map(|cell| points[cell]);
                    out.triangles.extend(match solid {
                        true => [[a, b, c], [a, c, d]],
                        false => [[a, c, b], [a, d, c]],
                    });
                }
            }
        }
        out
    }
}

/// The middle of all places where a side of a cell crosses the surface, in parts of the cell.
fn middle_of_crossings(d: [f32; 8]) -> Option<[f32; 3]> {
    let (mut sum, mut count) = ([0.0; 3], 0.0);
    let solid = (0..8).filter(|i| d[*i] < 0.0).count();
    if solid == 0 || solid == 8 {
        return None;
    }
    for (a, axis) in (0..8).flat_map(|a| (0..3).map(move |axis| (a, axis))) {
        let b = a | 1 << axis;
        if a != b && (d[a] < 0.0) != (d[b] < 0.0) {
            for (k, sum) in sum.iter_mut().enumerate() {
                *sum += (a >> k & 1) as f32;
            }
            sum[axis] += d[a] / (d[a] - d[b]);
            count += 1.0;
        }
    }
    Some(sum.map(|v| v / count))
}

impl BlobMesh3d {
    /// Adds a point, moved onto the surface by at most `most`.
    fn point(&mut self, p: [f32; 3], (d, slope, material): Sample, most: f32) {
        let long = dot(slope, slope).sqrt();
        // In a crease the slopes of two sides cancel out.
        let normal = if long > 1e-3 {
            slope.map(|v| v / long)
        } else {
            [0.0, 1.0, 0.0]
        };
        let by = (d / long.max(0.25)).clamp(-most, most);
        self.points.push([0, 1, 2].map(|k| p[k] - normal[k] * by));
        self.normals.push(normal);
        self.materials.push(material);
    }
}

//! A shape as a mesh, made once: a prop to draw, or something to collide with.
//!
//! It works as the surface of a field does, with a point in every cell that the surface passes through and a square
//! around every side of a cell that crosses it. Here the formula itself is asked for the places and the slopes, so
//! nothing is rounded to a 64th of a cell, and a point can be put on an edge or a corner of the shape.

use crate::def::CellSize3;
use crate::shape::Shape3;
use crate::surface::{area, around, cut};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::fmt;
use fixed::{Fx, Vec3Fx, isqrt_u64};
use geom3d::triangle_normal;

/// What becomes of the edges and corners of a shape in a mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edges3 {
    /// They are kept, as on a machine part. Surfaces that meet at more than about 40 degrees are shaded apart.
    #[default]
    Sharp,
    /// They are cut off within a cell and shaded smoothly, as on dug ground.
    Round,
}

/// Plain numbers of a mesh made from a [`Shape3`], in the metres of the shape. Its triangles close: every edge has a
/// partner that runs the other way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShapeMesh3 {
    /// Each place once, so that a collider made from them knows which triangles meet.
    pub points: Vec<Vec3Fx>,
    /// What the shape is made of at each point.
    pub materials: Vec<u8>,
    /// Places in `points`, counterclockwise seen from outside. Each has an area.
    pub triangles: Vec<[u32; 3]>,
    /// Which way the surface faces at the corners of each triangle, one long.
    pub normals: Vec<[Vec3Fx; 3]>,
}

/// Why a shape could not be made into a mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShapeError3 {
    /// The shape has no end, as `ground` and `hills` have not. Intersect it with a block.
    Endless,
    /// The shape reaches farther than 16,384 metres from the zero point.
    TooFar,
    /// It would take more than [`Shape3::MOST_MESH_CELLS`] cells along a side.
    TooLarge([u32; 3]),
}

impl fmt::Display for ShapeError3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShapeError3::Endless => f.write_str(
                "the shape has no end, so it cannot be a mesh: intersect it with a block",
            ),
            ShapeError3::TooFar => {
                f.write_str("a shape must lie within 16384 metres of the zero point to be a mesh")
            }
            ShapeError3::TooLarge(got) => write!(
                f,
                "a mesh of this shape takes {got:?} cells, at most {} each way: use larger cells",
                Shape3::MOST_MESH_CELLS
            ),
        }
    }
}

impl core::error::Error for ShapeError3 {}

/// Cells a side of the cubes that are passed over at once.
const CUBE: usize = 8;
/// The cosines of 30 and 40 degrees, for normals of the length [`ONE`].
const ALIKE: i64 = (ONE * ONE) * 866 / 1000;
const SMOOTH: i64 = (ONE * ONE) * 766 / 1000;
const ONE: i64 = 1 << 14;

/// A place where a side of a cell passes through the surface.
struct Crossing {
    /// The sample at the low end of the side, and the axis along which the side goes.
    low: [usize; 3],
    axis: usize,
    /// Whether the shape is at the low end.
    outward: bool,
    at: [i64; 3],
    normal: [i64; 3],
    /// Whether `normal` is that of one side of the shape, and not of an edge.
    whole: bool,
}

fn dot(a: [i64; 3], b: [i64; 3]) -> i64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn cross(a: [i64; 3], b: [i64; 3]) -> [i64; 3] {
    [0, 1, 2].map(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        a[j] * b[k] - a[k] * b[j]
    })
}

/// The same way, `long` long, or nothing for no way at all.
fn unit(v: [i64; 3], long: i64) -> [i64; 3] {
    let most = v.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    if most == 0 {
        return v;
    }
    // Thirty bits each, so that the squares fit and a short one keeps its direction.
    let bits = 64 - most.leading_zeros() as i32;
    let v = v.map(|c| {
        if bits > 30 {
            c >> (bits - 30)
        } else {
            c << (30 - bits)
        }
    });
    let length = i64::from(isqrt_u64(v.iter().map(|c| c.unsigned_abs().pow(2)).sum()));
    v.map(|c| c * long / length)
}

fn point(v: [i64; 3]) -> Vec3Fx {
    let [x, y, z] = v.map(|c| Fx(c as i32));
    Vec3Fx::new(x, y, z)
}

/// The grid over a shape: a sample in every corner of a cell, and a layer of cells of air around everything solid.
struct Grid {
    shift: u32,
    low: [i64; 3],
    cells: [usize; 3],
}

impl Grid {
    fn over(shape: &Shape3, cell: CellSize3) -> Result<Grid, ShapeError3> {
        let shift = cell.shift();
        let [low, high] = shape.raw_bounds().ok_or(ShapeError3::Endless)?;
        if low.iter().chain(&high).any(|v| v.abs() > 1 << 30) {
            return Err(ShapeError3::TooFar);
        }
        let low = low.map(|v| (v >> shift) - 1);
        let cells = [0, 1, 2].map(|i| ((high[i] >> shift) + 2 - low[i]) as usize);
        if cells.iter().any(|n| *n > Shape3::MOST_MESH_CELLS as usize) {
            return Err(ShapeError3::TooLarge(cells.map(|n| n as u32)));
        }
        Ok(Grid { shift, low, cells })
    }

    fn place(&self, sample: [usize; 3]) -> [i64; 3] {
        [0, 1, 2].map(|i| (self.low[i] + sample[i] as i64) << self.shift)
    }

    /// Where the surface passes through the sides of cells. Each side belongs to the cube with its low end.
    fn crossings(&self, shape: &Shape3) -> Vec<Crossing> {
        let mut found = Vec::new();
        let count = self.cells.map(|n| n.div_ceil(CUBE));
        // From the middle of a cube to its farthest corner is under 7 cells.
        let reach = 7 << self.shift;
        for i in 0..count.iter().product() {
            let cube = [
                i % count[0],
                i / count[0] % count[1],
                i / count[0] / count[1],
            ];
            let first = cube.map(|c| c * CUBE);
            let middle = self.place(first.map(|c| c + CUBE / 2));
            // The slope is measured a little beside the cube.
            let (near, d) = shape.near(point(middle), reach + (1 << self.shift));
            if i64::from(d.0).abs() > reach + 4 + shape.node_count() as i64 {
                continue;
            }
            let mut room = Vec::new();
            let mut ask = |p: [i64; 3]| i64::from(near.sample(point(p), &mut room).0.0);
            const N: usize = CUBE + 1;
            let at = |i: usize| [i % N, i / N % N, i / N / N];
            let mut inside = [false; N * N * N];
            for (i, inside) in inside.iter_mut().enumerate() {
                let offset = at(i);
                *inside = ask(self.place([0, 1, 2].map(|k| first[k] + offset[k]))) < 0;
            }
            for i in 0..inside.len() {
                let offset = at(i);
                if offset.contains(&CUBE) {
                    continue;
                }
                for (axis, step) in [1, N, N * N].into_iter().enumerate() {
                    if inside[i] != inside[i + step] {
                        let low = [0, 1, 2].map(|k| first[k] + offset[k]);
                        found.push(self.crossing(low, axis, inside[i], &mut ask));
                    }
                }
            }
        }
        found
    }

    /// Which way the distance grows, from two places on each axis, and whether that is the way of one side alone. Beside
    /// an edge two sides mix, which shortens the slope.
    fn slope(&self, at: [i64; 3], ask: &mut impl FnMut([i64; 3]) -> i64) -> ([i64; 3], bool) {
        let mut best = ([0; 3], 0);
        for finer in [0, 2, 4] {
            let step = 1 << (self.shift - 5 - finer);
            let slope = [0, 1, 2].map(|k| {
                let mut side = |by: i64| {
                    let mut p = at;
                    p[k] += by;
                    ask(p)
                };
                (side(step) - side(-step)) << finer
            });
            // Out of 128, where a whole slope is as long as the way between the two places.
            let long = dot(slope, slope) >> (2 * (self.shift - 5) + 2 - 7);
            if long > best.1 {
                best = (slope, long);
            }
            if long >= 124 {
                break;
            }
        }
        (best.0, best.1 >= 124)
    }

    fn crossing(
        &self,
        low: [usize; 3],
        axis: usize,
        outward: bool,
        ask: &mut impl FnMut([i64; 3]) -> i64,
    ) -> Crossing {
        let mut at = self.place(low);
        // By halving, until the last step in the shape and the first out of it lie side by side.
        let (mut solid, mut air) = (at[axis], at[axis] + (1 << self.shift));
        if !outward {
            (solid, air) = (air, solid);
        }
        while (air - solid).abs() > 1 {
            at[axis] = (air + solid) / 2;
            if ask(at) < 0 {
                solid = at[axis];
            } else {
                air = at[axis];
            }
        }
        at[axis] = air;
        let (slope, whole) = self.slope(at, ask);
        let mut normal = unit(slope, ONE);
        if normal == [0; 3] {
            normal[axis] = if outward { ONE } else { -ONE };
        }
        Crossing {
            low,
            axis,
            outward,
            at,
            normal,
            whole,
        }
    }
}

/// A flat that touches the surface: a place on it, and which way it faces.
type Flat = ([i64; 3], [i64; 3]);

/// The place that lies on all the flats, as near as there is one, looked for from `from`.
fn meeting(flats: &[Flat], mut from: [i64; 3]) -> [i64; 3] {
    // The least squares of the distances to the flats. A pull towards `from` decides where they leave it open, along an
    // edge or on one flat. Each further time takes out most of what the pull cost before.
    for _ in 0..4 {
        let pull = ONE * ONE / 128;
        let mut rows = [[pull, 0, 0], [0, pull, 0], [0, 0, pull]];
        let mut right = [0; 3];
        for (at, normal) in flats {
            let off = dot(*normal, [0, 1, 2].map(|i| at[i] - from[i]));
            for i in 0..3 {
                right[i] += normal[i] * off;
                for k in 0..3 {
                    rows[i][k] += normal[i] * normal[k];
                }
            }
        }
        // The rows are the same as the columns, so either way round is the inverse.
        let turned = [0, 1, 2].map(|i| cross(rows[(i + 1) % 3], rows[(i + 2) % 3]));
        let times = |a: [i64; 3], b: [i64; 3]| -> i128 {
            (0..3).map(|i| i128::from(a[i]) * i128::from(b[i])).sum()
        };
        let whole = times(rows[0], turned[0]).max(1);
        from = [0, 1, 2].map(|i| from[i] + (times(turned[i], right) / whole) as i64);
    }
    from
}

impl Grid {
    /// The point of a cell, from the places where its sides cross the surface.
    fn point_of(&self, cell: [usize; 3], cells: &Cells, edges: Edges3, shape: &Shape3) -> Vec3Fx {
        let mut flats: Vec<Flat> = cells[&cell]
            .iter()
            .map(|hit| (hit.at, hit.normal))
            .collect();
        let count = flats.len() as i64;
        let middle = [0, 1, 2].map(|i| flats.iter().map(|f| f.0[i]).sum::<i64>().div_euclid(count));
        let mut room = Vec::new();
        let mut ask = |p: [i64; 3]| i64::from(shape.sample(point(p), &mut room).0.0);
        let alike = flats
            .iter()
            .all(|a| flats.iter().all(|b| dot(a.1, b.1) >= ALIKE));
        if edges == Edges3::Round || alike {
            return point(middle);
        }
        // On an edge itself a crossing knows neither side. The others, or the formula below, know them better.
        if cells[&cell].iter().any(|hit| hit.whole) {
            let mut hits = cells[&cell].iter();
            flats.retain(|_| hits.next().is_some_and(|hit| hit.whole));
        }
        let (low, size) = (self.place(cell), 1 << self.shift);
        let held = |at: [i64; 3]| [0, 1, 2].map(|i| at[i].clamp(low[i], low[i] + size));
        // The axis on which a place lies farthest out of the cell, and how far.
        let out = |at: [i64; 3]| {
            let far = [0, 1, 2].map(|i| (at[i] - held(at)[i]).abs());
            (0..3).map(|i| (far[i], i)).max().unwrap_or_default()
        };
        let plain = meeting(&flats, middle);
        let mut found = Vec::new();
        // A corner can have a side that crosses no side of the cell. The formula knows it, if asked at the meeting place
        // of the others and a little along the edge between them, both ways.
        let edge = flats
            .iter()
            .map(|f| cross(flats[0].1, f.1))
            .max_by_key(|c| dot(c.map(|v| v >> 14), c.map(|v| v >> 14)));
        let along = unit(edge.unwrap_or_default(), size * 3 / 4);
        for way in [0, 1, -1] {
            let ask_at = [0, 1, 2].map(|i| plain[i] + way * along[i]);
            let off = ask(ask_at);
            if off.abs() > size >> 8 {
                let normal = unit(self.slope(ask_at, &mut ask).0, ONE);
                flats.push((
                    [0, 1, 2].map(|i| ask_at[i] - ((off * normal[i]) >> 14)),
                    normal,
                ));
                found.push(meeting(&flats, middle));
                flats.pop();
            }
        }
        found.push(plain);
        // An edge has many places. One in the cell is best, so the sides that the nearest lies out of join the flats.
        let (own, mut within) = (flats.len(), plain);
        for _ in 0..2 {
            if let (1.., axis) = out(within) {
                let mut normal = [0; 3];
                normal[axis] = ONE;
                flats.push((held(within), normal));
                within = meeting(&flats, middle);
            }
        }
        found.push(within);
        // The one that lies on the shape and in the cell, or nearest to them. A tip may stick out into a cell that has no
        // point of its own.
        let mut off = |at: [i64; 3]| {
            let off = |f: &Flat| dot(f.1, [0, 1, 2].map(|i| at[i] - f.0[i])).abs() >> 14;
            flats[..own].iter().map(off).fold(ask(at).abs(), i64::max) >> (self.shift - 8)
        };
        let past = |at: [i64; 3]| {
            let other = [0, 1, 2].map(|i| cell[i] as i64 + ((at[i] - low[i]) >> self.shift));
            let taken = cells.contains_key(&other.map(|v| v as usize));
            if taken {
                out(at).0 >> (self.shift - 8)
            } else {
                0
            }
        };
        let on = found
            .into_iter()
            .map(|at| (off(at), at))
            .filter(|(off, _)| *off <= 16);
        let best = on.min_by_key(|(off, at)| past(*at) + 16 * *off);
        match best {
            Some((_, at)) if out(at).0 <= size => point(at),
            _ if ask(held(plain)).abs() < ask(middle).abs() => point(held(plain)),
            _ => point(middle),
        }
    }
}

/// The crossings around each cell that has any.
type Cells<'a> = BTreeMap<[usize; 3], Vec<&'a Crossing>>;

impl Shape3 {
    /// The most cells that a mesh takes along a side.
    pub const MOST_MESH_CELLS: u32 = 256;

    /// How many cells a mesh of the shape takes each way, or why it cannot be one. It answers at once, without making it.
    pub fn mesh_cells(&self, cell: CellSize3) -> Result<[u32; 3], ShapeError3> {
        Ok(Grid::over(self, cell)?.cells.map(|n| n as u32))
    }

    /// The shape as a mesh, for a prop such as an arch, a rock or a machine part. It takes from a millisecond to a
    /// second or so, so make it while a level loads. A detail smaller than about two cells is lost.
    ///
    /// The numbers are the same on every platform, so a simulation may collide with them.
    pub fn to_mesh(&self, cell: CellSize3, edges: Edges3) -> Result<ShapeMesh3, ShapeError3> {
        let grid = Grid::over(self, cell)?;
        let crossings = grid.crossings(self);
        let mut cells = Cells::new();
        for hit in &crossings {
            for cell in around(hit.low, hit.axis) {
                cells.entry(cell).or_default().push(hit);
            }
        }
        let mut out = ShapeMesh3::default();
        let mut index = BTreeMap::new();
        for cell in cells.keys() {
            index.insert(*cell, out.points.len() as u32);
            let p = grid.point_of(*cell, &cells, edges, self);
            out.points.push(p);
            out.materials.push(self.material_at(p));
        }
        for hit in &crossings {
            let square = around(hit.low, hit.axis).map(|cell| index[&cell]);
            out.square(self, square, hit);
        }
        out.face(edges);
        Ok(out)
    }
}

impl ShapeMesh3 {
    fn corners(&self, triangle: [u32; 3]) -> [Vec3Fx; 3] {
        triangle.map(|i| self.points[i as usize])
    }

    /// Cuts a square in two along the side that lies nearer to the surface, unless a half would be flat or face back.
    fn square(&mut self, shape: &Shape3, [a, b, c, d]: [u32; 4], hit: &Crossing) {
        let ways = [[a, b, c, d], [b, c, d, a]].map(|square| {
            let halves = cut(square, hit.outward);
            let facing = halves.map(|t| {
                let area = area(self.corners(t));
                (0..3)
                    .map(|i| i128::from(area[i]) * i128::from(hit.normal[i]))
                    .sum::<i128>()
            });
            let bad = facing[0].min(facing[1]) * 16 <= facing[0].max(facing[1]);
            let [from, to] = [square[0], square[2]].map(|i| self.points[i as usize]);
            let middle = |a: Fx, b: Fx| Fx(((i64::from(a.0) + i64::from(b.0)) >> 1) as i32);
            let middle = Vec3Fx::new(
                middle(from.x, to.x),
                middle(from.y, to.y),
                middle(from.z, to.z),
            );
            (bad, shape.distance(middle).abs(), halves)
        });
        let [first, second] = ways;
        let halves = if (second.0, second.1) < (first.0, first.1) {
            second.2
        } else {
            first.2
        };
        for half in halves {
            // Where points fall together, a half has no area.
            if triangle_normal(self.corners(half)).is_some() {
                self.triangles.push(half);
            }
        }
    }

    /// Finds which way each corner of each triangle faces: as the triangles around the point do, weighed by their area,
    /// of which sharp edges leave out those that face another way.
    fn face(&mut self, edges: Edges3) {
        let areas: Vec<[i64; 3]> = self
            .triangles
            .iter()
            .map(|t| area(self.corners(*t)))
            .collect();
        let ways: Vec<[i64; 3]> = areas.iter().map(|a| unit(*a, ONE)).collect();
        let mut around: Vec<Vec<usize>> = alloc::vec![Vec::new(); self.points.len()];
        for (i, triangle) in self.triangles.iter().enumerate() {
            triangle.iter().for_each(|p| around[*p as usize].push(i));
        }
        self.normals = self
            .triangles
            .iter()
            .zip(&ways)
            .map(|(triangle, way)| {
                triangle.map(|p| {
                    let near = around[p as usize].iter();
                    let near =
                        near.filter(|i| edges == Edges3::Round || dot(ways[**i], *way) >= SMOOTH);
                    let sum = near.fold([0; 3], |sum: [i64; 3], i| {
                        [0, 1, 2].map(|k| sum[k] + areas[*i][k])
                    });
                    let normal = unit(sum, 1 << 16);
                    point(if normal == [0; 3] {
                        way.map(|c| c << 2)
                    } else {
                        normal
                    })
                })
            })
            .collect();
    }
}

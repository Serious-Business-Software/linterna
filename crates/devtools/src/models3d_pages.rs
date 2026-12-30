//! Cuts a mesh in clusters into pages that are loaded one by one, and a coarse mesh that is always there.
//!
//! Pages are numbered from the coarsest level down, since a finer page is of no use without those above it. Inside a level
//! the groups follow a curve through space, so that a page holds neighbours.

use crate::models3d_clusters::along_curve;
use crate::models3d_opt::OptimizedSubmesh;
use assets3d::{
    Asset3dError, ClusteredPart3d, PAGE_INDICES, PAGE_VERTEX_BYTES, Page3d, PagedCluster3d,
    PagedPart3d, crc32_ieee,
};
use miniz_oxide::deflate::compress_to_vec;
use rayon::prelude::*;
use std::cmp::Reverse;

/// The coarse mesh of a part, and its pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoarseAndPages {
    pub vertex_bytes: Vec<u8>,
    pub indices: Vec<u32>,
    pub part: PagedPart3d,
}

/// Some triangles with their own copy of the vertices.
#[derive(Default)]
struct Piece {
    vertices: Vec<u32>,
    indices: Vec<u32>,
}

/// Gives vertices new numbers, piece by piece.
struct Numbers(Vec<Option<u32>>);

impl Numbers {
    /// How many of these vertices have no number yet. They get one when `keep` is set, or lose it again.
    fn add(&mut self, piece: &mut Piece, tris: &[u32], keep: bool) -> usize {
        let from = piece.vertices.len();
        for &v in tris {
            let next = piece.vertices.len() as u32;
            self.0[v as usize].get_or_insert_with(|| {
                piece.vertices.push(v);
                next
            });
        }
        let new = piece.vertices.len() - from;
        if keep {
            let numbers = tris.iter().filter_map(|&v| self.0[v as usize]);
            piece.indices.extend(numbers);
        } else {
            for v in piece.vertices.drain(from..) {
                self.0[v as usize] = None;
            }
        }
        new
    }

    fn finish(&mut self, piece: &mut Piece) -> Piece {
        for &v in &piece.vertices {
            self.0[v as usize] = None;
        }
        std::mem::take(piece)
    }
}

fn corners(tris: &[u32], positions: &[[f32; 3]]) -> [[f32; 3]; 2] {
    let ends = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    tris.iter().fold(ends, |[low, high], &v| {
        let p = positions[v as usize];
        [
            [0, 1, 2].map(|k| low[k].min(p[k])),
            [0, 1, 2].map(|k| high[k].max(p[k])),
        ]
    })
}

/// The groups in the order in which they fill pages, each with the clusters it replaces and their indices.
fn in_order(part: &ClusteredPart3d, all: &[u32], positions: &[[f32; 3]]) -> Vec<(u32, Vec<usize>)> {
    let mut uses: Vec<Vec<usize>> = vec![Vec::new(); part.groups.len()];
    for (i, c) in part.clusters.iter().enumerate() {
        if let Some(g) = c.used_by {
            uses[g as usize].push(i);
        }
    }
    let mut levels: Vec<u32> = Vec::with_capacity(uses.len());
    for uses in &uses {
        let made = uses.iter().filter_map(|&c| part.clusters[c].made_by);
        let highest = made.map(|g| levels[g as usize] + 1).max();
        levels.push(highest.unwrap_or(0));
    }
    let middles: Vec<[f64; 3]> = uses
        .iter()
        .map(|uses| {
            let tris = uses.iter().map(|&c| indices(part, all, c));
            let [low, high] = corners(&tris.collect::<Vec<_>>().concat(), positions);
            [0, 1, 2].map(|k| (f64::from(low[k]) + f64::from(high[k])) / 2.0)
        })
        .collect();
    let end = |k: usize, pick: fn(f64, f64) -> f64, from| {
        middles.iter().fold(from, |e: f64, m| pick(e, m[k]))
    };
    let low = [0, 1, 2].map(|k| end(k, f64::min, f64::MAX));
    let size = (0..3).fold(0.0, |s: f64, k| s.max(end(k, f64::max, f64::MIN) - low[k]));
    let mut order: Vec<_> = (0..).zip(uses).collect();
    order.sort_by_key(|(g, _)| {
        let along = along_curve(middles[*g as usize], low, size);
        (Reverse(levels[*g as usize]), along, *g)
    });
    order
}

fn indices<'a>(part: &ClusteredPart3d, all: &'a [u32], cluster: usize) -> &'a [u32] {
    let c = &part.clusters[cluster];
    &all[c.first as usize..][..c.count as usize]
}

/// Cuts `part`, whose full mesh has the triangles `full`. The pages go behind those that `bytes` has.
pub fn into_pages(
    opt: &OptimizedSubmesh,
    full: &[u32],
    part: &ClusteredPart3d,
    bytes: &mut Vec<u8>,
) -> Result<CoarseAndPages, Asset3dError> {
    let stride = opt.format.byte_stride();
    let vertex = |v: u32| &opt.vertex_bytes[v as usize * stride..][..stride];
    let float = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let position = |v| [0, 4, 8].map(|o| float(&vertex(v)[o..]));
    let positions: Vec<_> = (0..opt.vertex_count).map(position).collect();
    let all = [full, &part.simpler].concat();
    let mut numbers = Numbers(vec![None; positions.len()]);
    let mut clusters = Vec::with_capacity(part.clusters.len());
    let mut add = |c: usize| {
        let of = &part.clusters[c];
        clusters.push(PagedCluster3d {
            made_by: of.made_by,
            used_by: of.used_by,
            count: of.count,
            corners: corners(indices(part, &all, c), &positions).map(|c| c.map(f32::to_bits)),
        });
    };
    let mut coarse = Piece::default();
    for (c, _) in part
        .clusters
        .iter()
        .enumerate()
        .filter(|c| c.1.used_by.is_none())
    {
        numbers.add(&mut coarse, indices(part, &all, c), true);
        add(c);
    }
    let coarse = numbers.finish(&mut coarse);
    let mut groups: Vec<_> = part.groups.iter().map(|&g| (g, 0)).collect();
    let (mut pieces, mut piece) = (Vec::new(), Piece::default());
    for (g, uses) in in_order(part, &all, &positions) {
        let tris: Vec<_> = uses.iter().map(|&c| indices(part, &all, c)).collect();
        let tris = tris.concat();
        let fits = |piece: &mut Piece, numbers: &mut Numbers| {
            let vertices = piece.vertices.len() + numbers.add(piece, &tris, false);
            let indices = piece.indices.len() + tris.len();
            vertices * stride <= PAGE_VERTEX_BYTES && indices <= PAGE_INDICES
        };
        if !fits(&mut piece, &mut numbers) {
            if !piece.indices.is_empty() {
                pieces.push(numbers.finish(&mut piece));
            }
            if !fits(&mut piece, &mut numbers) {
                return Err(Asset3dError::InvalidL3d("a group larger than a page"));
            }
        }
        numbers.add(&mut piece, &tris, true);
        groups[g as usize].1 = pieces.len() as u32;
        uses.into_iter().for_each(&mut add);
    }
    if !piece.indices.is_empty() {
        pieces.push(piece);
    }
    let copy = |vertices: &[u32]| -> Vec<u8> {
        vertices.iter().flat_map(|&v| vertex(v)).copied().collect()
    };
    let stored: Vec<Vec<u8>> = pieces
        .par_iter()
        .map(|p| {
            let mut raw = copy(&p.vertices);
            raw.extend(p.indices.iter().flat_map(|&i| (i as u16).to_le_bytes()));
            compress_to_vec(&raw, 6)
        })
        .collect();
    let mut pages = Vec::with_capacity(pieces.len());
    for (piece, stored) in pieces.iter().zip(stored) {
        let count =
            |n: usize| u32::try_from(n).map_err(|_| Asset3dError::InvalidL3d("too many pages"));
        pages.push(Page3d {
            first: count(bytes.len())?,
            stored: count(stored.len())?,
            vertices: count(piece.vertices.len())?,
            indices: count(piece.indices.len())?,
            crc32: crc32_ieee(&stored),
        });
        bytes.extend(stored);
    }
    Ok(CoarseAndPages {
        vertex_bytes: copy(&coarse.vertices),
        indices: coarse.indices,
        part: PagedPart3d {
            groups,
            clusters,
            pages,
        },
    })
}

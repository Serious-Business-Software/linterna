//! A mesh with its simpler clusters, drawn at a mix of levels.
#![allow(dead_code)]

use assets3d::ClusteredPart3d;
use devtools::models3d_cluster_levels::{ClusterMesh, cluster_levels};
use std::collections::BTreeMap;

type Mesh = (Vec<[f32; 3]>, Vec<[u32; 3]>);

pub struct Built {
    pub mesh: Mesh,
    pub full: Vec<u32>,
    pub part: ClusteredPart3d,
}

fn normals(mesh: &Mesh) -> Vec<[f32; 3]> {
    let mut sums = vec![[0.0f32; 3]; mesh.0.len()];
    for t in &mesh.1 {
        let [a, b, c] = t.map(|v| mesh.0[v as usize]);
        let [u, v] = [b, c].map(|p| [0, 1, 2].map(|k| p[k] - a[k]));
        let n =
            [0, 1, 2].map(|k| u[(k + 1) % 3] * v[(k + 2) % 3] - u[(k + 2) % 3] * v[(k + 1) % 3]);
        for &v in t {
            (0..3).for_each(|k| sums[v as usize][k] += n[k]);
        }
    }
    sums.into_iter()
        .map(|n| {
            let l = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-12);
            n.map(|v| v / l)
        })
        .collect()
}

pub fn built(mesh: Mesh, color: impl Fn([f32; 3]) -> [f32; 8]) -> Built {
    let indices: Vec<u32> = mesh.1.iter().flatten().copied().collect();
    let attrs: Vec<_> = mesh.0.iter().map(|&p| color(p)).collect();
    let (full, part) = cluster_levels(&ClusterMesh {
        positions: &mesh.0,
        normals: &normals(&mesh),
        attrs: &attrs,
        locked: &vec![false; mesh.0.len()],
        indices: &indices,
    });
    Built { mesh, full, part }
}

impl Built {
    /// The triangles drawn when the groups in `above` are too far off to be shown simpler.
    pub fn drawn(&self, above: &[bool]) -> Vec<[u32; 3]> {
        let all: Vec<u32> = self
            .full
            .iter()
            .chain(&self.part.simpler)
            .copied()
            .collect();
        let is = |g: Option<u32>, none: bool| g.map_or(none, |g| above[g as usize]);
        let shown = self.part.clusters.iter();
        let shown = shown.filter(|c| !is(c.made_by, false) && is(c.used_by, true));
        shown
            .flat_map(|c| &all[c.first as usize..(c.first + c.count) as usize])
            .copied()
            .collect::<Vec<u32>>()
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]])
            .collect()
    }

    /// A group that uses what a group in `above` made is above too.
    pub fn settle(&self, mut above: Vec<bool>) -> Vec<bool> {
        for g in 0..above.len() {
            for c in &self.part.clusters {
                if let (Some(by), Some(user)) = (c.made_by, c.used_by)
                    && by as usize == g
                    && above[g]
                {
                    above[user as usize] = true;
                }
            }
        }
        above
    }

    pub fn beyond(&self, error: f32) -> Vec<bool> {
        let groups = self.part.groups.iter();
        groups.map(|g| f32::from_bits(g.error) > error).collect()
    }

    /// The volume inside, and how many edges are open: those that are not passed as often one way as the other.
    pub fn closed(&self, tris: &[[u32; 3]]) -> (f64, usize) {
        let mut edges: BTreeMap<[u32; 2], i32> = BTreeMap::new();
        let mut volume = 0.0;
        for t in tris {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry([a.min(b), a.max(b)]).or_default() += if a < b { 1 } else { -1 };
            }
            let [a, b, c] = t.map(|v| self.mesh.0[v as usize].map(f64::from));
            volume += (0..3)
                .map(|k| a[k] * (b[(k + 1) % 3] * c[(k + 2) % 3] - b[(k + 2) % 3] * c[(k + 1) % 3]))
                .sum::<f64>()
                / 6.0;
        }
        (volume, edges.values().filter(|&&n| n != 0).count())
    }
}

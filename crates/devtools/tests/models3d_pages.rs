//! A mesh in pages has the same triangles in the same groups as the one it was cut from.

mod support {
    pub mod ball;
    pub mod parts;
}

use assets3d::{
    ClusterGroup3d, ClusteredPart3d, PAGE_INDICES, PAGE_VERTEX_BYTES, PageMesh3d, PagedPart3d,
};
use devtools::models3d_levels::PartLevels;
use devtools::models3d_opt::{OptimizedSubmesh, optimize_submesh};
use devtools::models3d_pages::{CoarseAndPages, into_pages};
use support::ball::ball;
use support::parts::part;

struct Cut {
    opt: OptimizedSubmesh,
    full: Vec<u32>,
    part: ClusteredPart3d,
    paged: CoarseAndPages,
    bytes: Vec<u8>,
}

fn cut(size: i32) -> Cut {
    let opt = optimize_submesh(&part(&ball(size, 0.1)), false);
    let levels = PartLevels::new(&opt, None, false);
    let part = levels.clusters.unwrap();
    let mut bytes = vec![1, 2, 3];
    let paged = into_pages(&opt, &levels.indices, &part, &mut bytes).unwrap();
    Cut {
        opt,
        full: levels.indices,
        part,
        paged,
        bytes,
    }
}

fn read(cut: &Cut) -> Vec<PageMesh3d> {
    let pages = cut.paged.part.pages.iter();
    let stride = cut.opt.format.byte_stride();
    pages
        .map(|p| p.read(&cut.bytes, 0, stride).unwrap())
        .collect()
}

type Triangles = Vec<Vec<u8>>;

/// The triangles of a cluster as the bytes of their vertices.
fn triangles(indices: impl Iterator<Item = u32>, vertices: &[u8], stride: usize) -> Triangles {
    let bytes = |v: &u32| vertices[*v as usize * stride..][..stride].to_vec();
    let indices: Vec<u32> = indices.collect();
    let each = indices.chunks_exact(3);
    each.map(|t| t.iter().flat_map(bytes).collect()).collect()
}

/// What a cluster belongs to, its triangles and its corners.
type Seen = (Option<u32>, Option<u32>, Triangles);

fn before(cut: &Cut) -> Vec<Seen> {
    let all = [&cut.full[..], &cut.part.simpler].concat();
    let stride = cut.opt.format.byte_stride();
    let each = cut.part.clusters.iter().map(|c| {
        let own = all[c.first as usize..][..c.count as usize].iter().copied();
        let tris = triangles(own, &cut.opt.vertex_bytes, stride);
        (c.made_by, c.used_by, tris)
    });
    let mut all: Vec<_> = each.collect();
    all.sort();
    all
}

fn after(cut: &Cut) -> Vec<Seen> {
    let (pages, stride) = (read(cut), cut.opt.format.byte_stride());
    let part = &cut.paged.part;
    let mut done = vec![0usize; pages.len() + 1];
    let mut all = Vec::new();
    for c in &part.clusters {
        let page = c.used_by.map(|g| part.groups[g as usize].1 as usize);
        let from = &mut done[page.unwrap_or(pages.len())];
        let range = *from..*from + c.count as usize;
        *from = range.end;
        let tris = match page {
            Some(p) => {
                let own = pages[p].indices[range].iter().map(|&i| u32::from(i));
                triangles(own, &pages[p].vertices, stride)
            }
            None => {
                let own = cut.paged.indices[range].iter().copied();
                triangles(own, &cut.paged.vertex_bytes, stride)
            }
        };
        let [low, high] = c.corners.map(|c| c.map(f32::from_bits));
        for v in tris.iter().flat_map(|t| t.chunks_exact(stride)) {
            for k in 0..3 {
                let at = f32::from_le_bytes(v[k * 4..][..4].try_into().unwrap());
                assert!((low[k]..=high[k]).contains(&at));
            }
        }
        all.push((c.made_by, c.used_by, tris));
    }
    all.sort();
    all
}

#[test]
fn no_triangle_is_lost_added_or_changed() {
    let cut = cut(60);
    assert!(before(&cut) == after(&cut));
    // The coarse mesh is small, and has no vertex that it does not use.
    assert!(cut.paged.indices.len() * 50 < cut.full.len());
    let vertices = cut.paged.vertex_bytes.len() / cut.opt.format.byte_stride();
    let used: std::collections::BTreeSet<_> = cut.paged.indices.iter().collect();
    assert_eq!(used.len(), vertices);
    assert_eq!(cut.bytes[..3], [1, 2, 3]);
}

#[test]
fn pages_are_well_filled_and_no_larger_than_allowed() {
    let cut = cut(60);
    let pages = &cut.paged.part.pages;
    let bytes = |vertices: u32| vertices as usize * cut.opt.format.byte_stride();
    for p in pages {
        assert!(bytes(p.vertices) <= PAGE_VERTEX_BYTES && p.indices as usize <= PAGE_INDICES);
    }
    let full = |p: &assets3d::Page3d| {
        let most = [
            bytes(p.vertices) as f64 / PAGE_VERTEX_BYTES as f64,
            f64::from(p.indices) / PAGE_INDICES as f64,
        ];
        most[0].max(most[1])
    };
    let sum: f64 = pages[..pages.len() - 1].iter().map(full).sum();
    assert!(sum / (pages.len() - 1) as f64 > 0.75, "{sum}");
}

/// How often each group was made simpler.
fn levels(part: &PagedPart3d) -> Vec<u32> {
    let mut levels = vec![0; part.groups.len()];
    for g in 0..levels.len() {
        for c in part.clusters.iter().filter(|c| c.used_by == Some(g as u32)) {
            let made = c.made_by.map_or(0, |m| levels[m as usize] + 1);
            levels[g] = levels[g].max(made);
        }
    }
    levels
}

#[test]
fn coarser_pages_come_first() {
    let cut = cut(60);
    let part = &cut.paged.part;
    let levels = levels(part);
    let mut order: Vec<_> = (part.groups.iter().zip(&levels))
        .map(|((_, page), level)| (*page, std::cmp::Reverse(*level)))
        .collect();
    order.sort();
    assert!(order.windows(2).all(|w| w[0].1 <= w[1].1));
    assert!(levels.iter().max() > Some(&3));
}

#[test]
fn a_mesh_is_always_cut_the_same_way() {
    let [a, b] = [cut(43), cut(43)];
    assert!(a.paged == b.paged && a.bytes == b.bytes);
}

#[test]
fn a_group_that_fits_in_no_page_is_an_error() {
    let mut cut = cut(43);
    // Everything in one group, which nothing was made from.
    cut.part.groups = vec![ClusterGroup3d { error: 0 }];
    for c in &mut cut.part.clusters {
        (c.made_by, c.used_by) = (None, Some(0));
    }
    assert!(into_pages(&cut.opt, &cut.full, &cut.part, &mut Vec::new()).is_err());
}

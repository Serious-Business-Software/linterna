//! Deterministic 32-entry Forsyth linear-speed vertex-cache triangle reorder.

const CACHE_SIZE: usize = 32;
const CACHE_DECAY_POWER: f32 = 1.5;
const LAST_TRI_SCORE: f32 = 0.75;
const VALENCE_BOOST_SCALE: f32 = 2.0;
const VALENCE_BOOST_POWER: f32 = 0.5;

fn distinct_tri_verts(tri: [u32; 3]) -> impl Iterator<Item = u32> {
    [
        Some(tri[0]),
        (tri[1] != tri[0]).then_some(tri[1]),
        (tri[2] != tri[0] && tri[2] != tri[1]).then_some(tri[2]),
    ]
    .into_iter()
    .flatten()
}

fn vertex_score(cache_pos: i8, active_tris: u32) -> f32 {
    if active_tris == 0 {
        return -1.0;
    }
    let base = if cache_pos < 0 {
        0.0
    } else if cache_pos < 3 {
        LAST_TRI_SCORE
    } else {
        let scaler = 1.0 / (CACHE_SIZE as f32 - 3.0);
        let s = 1.0 - (f32::from(cache_pos) - 3.0) * scaler;
        s.max(0.0).powf(CACHE_DECAY_POWER)
    };
    base + VALENCE_BOOST_SCALE * (active_tris as f32).powf(-VALENCE_BOOST_POWER)
}

/// Reorders triangle indices for a 32-entry LRU post-transform vertex cache.
///
/// Preserves the exact triangle multiset and winding order. Ties break deterministically
/// by lowest original triangle index.
pub fn forsyth_reorder(indices: &[u32], vert_count: usize) -> Vec<u32> {
    let tri_count = indices.len() / 3;
    if tri_count == 0 {
        return Vec::new();
    }
    let tris: Vec<[u32; 3]> = indices
        .chunks_exact(3)
        .map(|c| [c[0], c[1], c[2]])
        .collect();
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); vert_count];
    for (ti, &tri) in tris.iter().enumerate() {
        for v in distinct_tri_verts(tri) {
            adj[v as usize].push(ti as u32);
        }
    }
    let mut active: Vec<u32> = adj.iter().map(|list| list.len() as u32).collect();
    let mut cache_pos = vec![-1i8; vert_count];
    let mut scores: Vec<f32> = active.iter().map(|&n| vertex_score(-1, n)).collect();
    let mut added = vec![false; tri_count];
    let mut cache: Vec<u32> = Vec::with_capacity(CACHE_SIZE + 3);
    let mut next_cache: Vec<u32> = Vec::with_capacity(CACHE_SIZE + 3);
    let mut out = Vec::with_capacity(tri_count * 3);
    let (mut best_tri, mut scan_cursor) = (None, 0usize);

    for _ in 0..tri_count {
        let ti = match best_tri {
            Some(t) => t,
            None => {
                while added[scan_cursor] {
                    scan_cursor += 1;
                }
                scan_cursor as u32
            }
        };
        added[ti as usize] = true;
        let tri = tris[ti as usize];
        out.extend_from_slice(&tri);

        next_cache.clear();
        for v in distinct_tri_verts(tri) {
            active[v as usize] -= 1;
            next_cache.push(v);
        }
        for &v in &cache {
            if !next_cache.contains(&v) {
                next_cache.push(v);
            }
        }
        for (pos, &v) in next_cache.iter().enumerate() {
            let vi = v as usize;
            cache_pos[vi] = if pos < CACHE_SIZE { pos as i8 } else { -1 };
            scores[vi] = vertex_score(cache_pos[vi], active[vi]);
        }
        next_cache.truncate(CACHE_SIZE);
        std::mem::swap(&mut cache, &mut next_cache);

        best_tri = None;
        let mut best_score = f32::NEG_INFINITY;
        for &v in &cache {
            for &cand in &adj[v as usize] {
                if added[cand as usize] {
                    continue;
                }
                let ct = tris[cand as usize];
                let s = scores[ct[0] as usize] + scores[ct[1] as usize] + scores[ct[2] as usize];
                if best_tri.is_none_or(|bt| s > best_score || (s == best_score && cand < bt)) {
                    best_score = s;
                    best_tri = Some(cand);
                }
            }
        }
    }
    out
}

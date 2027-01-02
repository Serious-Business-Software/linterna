//! Deterministic shared-vertex-buffer Garland-Heckbert QEM half-edge collapse LOD generator.
//!
//! Every collapse `u -> v` targets an existing vertex index `v`, so all LOD index ranges share
//! `LOD0`'s vertex buffer with zero extra vertex memory. `LOD0` preserves input index order;
//! coarser LODs (`k >= 1`) are Forsyth-reordered before concatenation.
//!
//! Vertex colours and texture coordinates count too: a collapse that would visibly shift them is refused, even when
//! that leaves a level with more triangles than its ratio asks for.
//!
//! `LodRange3d` thresholds:
//! - `LOD0`: `max_screen_error_px = 0`, `min_distance_fx = Fx::ZERO`.
//! - `LODk` (`k >= 1`): `error_world = sqrt(max_collapsed_qem)`,
//!   `min_distance_fx = max(error_world * 16 * k, bounding_radius * 4 * k)` (strictly increasing),
//!   `max_screen_error_px = max(k, ceil((error_world / bounding_radius) * 64))`.

pub use crate::models3d_qem::{SubmeshLodInputs, submesh_lod_inputs};

use crate::models3d_forsyth::forsyth_reorder;
use crate::models3d_lod_attrs::{AttrQuadrics, MAX_UV_SHIFT};
use crate::models3d_qem::{
    Quadric, add_quadric, bounding_radius, collapse_err_bits, dot3, fx_from_f64_clamped, sort3,
    tri_cross, tri_plane_quadric,
};
use assets3d::l3d2_meta::LodRange3d;
use fixed::Fx;
use game::d3::{GeneratedMesh3d, RiggedMesh3d, SkinWeights3d};
use std::collections::{BTreeMap, BTreeSet};

/// Minimum `LOD0` triangle count before automatic LOD generation activates.
pub const AUTO_LOD_MIN_TRIS: usize = 500;
/// Default LOD triangle-ratio ladder used when a manifest omits explicit `"lods"`.
pub const DEFAULT_LOD_RATIOS: [f32; 3] = [1.0, 0.5, 0.25];
const MIN_NORMAL_DOT: f64 = 0.1;
/// The distance at which one unit is about a pixel, in a picture of 720 lines and a view of 60 degrees.
pub(crate) const PIXEL_LINES: f64 = 720.0;

fn normalize_ratios(ratios: &[f32]) -> Vec<f32> {
    let mut targets: Vec<f32> = ratios
        .iter()
        .copied()
        .filter(|&r| r.is_finite() && r > 0.0 && r < 1.0)
        .collect();
    targets.sort_by(|a, b| b.total_cmp(a));
    targets.dedup();
    targets
}

pub(crate) struct Collapse<'a> {
    pos: Vec<[f64; 3]>,
    tris: Vec<[u32; 3]>,
    tri_alive: Vec<bool>,
    vert_tris: Vec<Vec<u32>>,
    alive: Vec<bool>,
    locked: Vec<bool>,
    bones: Option<&'a [[u8; 4]]>,
    quadrics: Vec<Quadric>,
    heap: BTreeSet<(u64, u32, u32)>,
    edge_key: BTreeMap<(u32, u32), u64>,
    pub(crate) live_tris: usize,
    max_qem_err: f64,
    attrs: Option<AttrQuadrics>,
    /// The squared distance that the largest allowed attribute error counts as when ordering collapses.
    attr_weight: f64,
    /// The largest attribute error that is allowed.
    attr_limit: f64,
}

impl<'a> Collapse<'a> {
    /// `locked` vertices stay where they are, and so do those on an edge that has not exactly two triangles. A vertex only
    /// ever goes to one with the same `bones`. With `hold_borders` those on an edge between different ones stay too.
    pub(crate) fn new(
        pos: Vec<[f64; 3]>,
        tris: Vec<[u32; 3]>,
        mut locked: Vec<bool>,
        bones: Option<&'a [[u8; 4]]>,
        hold_borders: bool,
        (attrs, attr_weight, attr_limit): (Option<AttrQuadrics>, f64, f64),
    ) -> Self {
        let (vc, live_tris) = (pos.len(), tris.len());
        let mut vert_tris = vec![Vec::new(); vc];
        let mut quadrics = vec![[0.0; 10]; vc];
        let mut edges: BTreeMap<[u32; 2], u32> = BTreeMap::new();
        for (ti, &t) in tris.iter().enumerate() {
            let k = tri_plane_quadric(&pos, t);
            for &v in &t {
                vert_tris[v as usize].push(ti as u32);
                quadrics[v as usize] = add_quadric(quadrics[v as usize], k);
            }
            for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
                *edges.entry([a.min(b), a.max(b)]).or_insert(0) += 1;
                if hold_borders && bones.is_some_and(|bs| bs[a as usize] != bs[b as usize]) {
                    locked[a as usize] = true;
                    locked[b as usize] = true;
                }
            }
        }
        for (&[a, b], &cnt) in &edges {
            if cnt != 2 {
                (locked[a as usize], locked[b as usize]) = (true, true);
            }
        }
        let mut st = Collapse {
            attrs,
            attr_weight,
            attr_limit,
            pos,
            tris,
            tri_alive: vec![true; live_tris],
            vert_tris,
            alive: vec![true; vc],
            locked,
            bones,
            quadrics,
            heap: BTreeSet::new(),
            edge_key: BTreeMap::new(),
            live_tris,
            max_qem_err: 0.0,
        };
        for &[a, b] in edges.keys() {
            st.push_edge(a, b);
            st.push_edge(b, a);
        }
        st
    }

    /// The triangles that are left.
    pub(crate) fn left(&self) -> impl Iterator<Item = [u32; 3]> + '_ {
        let alive = self.tris.iter().zip(&self.tri_alive);
        alive.filter(|(_, alive)| **alive).map(|(t, _)| *t)
    }

    fn push_edge(&mut self, u: u32, v: u32) {
        let (ui, vi) = (u as usize, v as usize);
        if u == v
            || !self.alive[ui]
            || !self.alive[vi]
            || self.locked[ui]
            || self.bones.is_some_and(|b| b[ui] != b[vi])
        {
            return;
        }
        let attr_err = self
            .attrs
            .as_ref()
            .map_or(0.0, |a| a.error(ui, vi, self.pos[vi]));
        if attr_err > self.attr_limit {
            self.remove_edge(u, v);
            return;
        }
        let err = f64::from_bits(collapse_err_bits(ui, vi, &self.pos, &self.quadrics));
        let bits = (err + attr_err * self.attr_weight).to_bits();
        if let Some(old) = self.edge_key.insert((u, v), bits) {
            self.heap.remove(&(old, u, v));
        }
        self.heap.insert((bits, u, v));
    }

    fn remove_edge(&mut self, u: u32, v: u32) {
        if let Some(old) = self.edge_key.remove(&(u, v)) {
            self.heap.remove(&(old, u, v));
        }
    }

    fn neighbors(&self, v: u32) -> BTreeSet<u32> {
        self.vert_tris[v as usize]
            .iter()
            .filter(|&&ti| self.tri_alive[ti as usize])
            .flat_map(|&ti| self.tris[ti as usize])
            .filter(|&x| x != v)
            .collect()
    }

    fn can_collapse(&self, u: u32, v: u32) -> bool {
        let (nu, nv) = (self.neighbors(u), self.neighbors(v));
        if !nu.contains(&v) {
            return false;
        }
        let v_tris: BTreeSet<[u32; 3]> = self.vert_tris[v as usize]
            .iter()
            .filter(|&&ti| self.tri_alive[ti as usize])
            .map(|&ti| sort3(self.tris[ti as usize]))
            .collect();
        let mut shared = Vec::with_capacity(2);
        for &ti in &self.vert_tris[u as usize] {
            if !self.tri_alive[ti as usize] {
                continue;
            }
            let t = self.tris[ti as usize];
            if t.contains(&v) {
                shared.extend(t.iter().copied().filter(|&x| x != u && x != v));
                continue;
            }
            let nt = t.map(|x| if x == u { v } else { x });
            if v_tris.contains(&sort3(nt)) {
                return false;
            }
            let (on, nn) = (tri_cross(&self.pos, t), tri_cross(&self.pos, nt));
            let (ol, nl) = (dot3(on, on).sqrt(), dot3(nn, nn).sqrt());
            if ol <= 1e-12 || nl <= 1e-12 || dot3(on, nn) <= MIN_NORMAL_DOT * ol * nl {
                return false;
            }
        }
        shared.len() == 2
            && shared[0] != shared[1]
            && nu
                .intersection(&nv)
                .all(|w| *w == shared[0] || *w == shared[1])
    }

    fn collapse(&mut self, u: u32, v: u32) {
        let (ui, vi) = (u as usize, v as usize);
        for w in self.neighbors(u) {
            self.remove_edge(u, w);
            self.remove_edge(w, u);
        }
        self.alive[ui] = false;
        let bits = collapse_err_bits(ui, vi, &self.pos, &self.quadrics);
        self.quadrics[vi] = add_quadric(self.quadrics[vi], self.quadrics[ui]);
        if let Some(attrs) = &mut self.attrs {
            attrs.merge(ui, vi);
        }
        self.max_qem_err = self.max_qem_err.max(f64::from_bits(bits));
        for ti in std::mem::take(&mut self.vert_tris[ui]) {
            if !self.tri_alive[ti as usize] {
                continue;
            }
            let t = self.tris[ti as usize];
            if t.contains(&v) {
                self.tri_alive[ti as usize] = false;
                self.live_tris -= 1;
                for &x in t.iter().filter(|&&x| x != u) {
                    self.vert_tris[x as usize].retain(|&id| id != ti);
                }
            } else {
                self.tris[ti as usize] = t.map(|x| if x == u { v } else { x });
                self.vert_tris[vi].push(ti);
            }
        }
        for w in self.neighbors(v) {
            self.push_edge(v, w);
            self.push_edge(w, v);
        }
    }

    pub(crate) fn collapse_until(&mut self, target_tris: usize) {
        while self.live_tris > target_tris {
            let Some((bits, u, v)) = self.heap.pop_first() else {
                break;
            };
            if self.edge_key.remove(&(u, v)) != Some(bits)
                || !self.alive[u as usize]
                || !self.alive[v as usize]
                || self.locked[u as usize]
            {
                continue;
            }
            if self.can_collapse(u, v) {
                self.collapse(u, v);
            }
        }
    }
}

/// Generates concatenated `LOD0..LODk` index ranges referencing `positions` without adding vertices.
pub fn generate_shared_vb_lods(
    positions: &[[f32; 3]],
    indices: &[u32],
    locked_vertices: &[bool],
    bone_ids: Option<&[[u8; 4]]>,
    ratios: &[f32],
) -> (Vec<u32>, Vec<LodRange3d>) {
    generate_shared_vb_lods_with_attrs(positions, indices, locked_vertices, bone_ids, &[], ratios)
}

/// [`generate_shared_vb_lods`], keeping `attrs`: for each vertex its colour (0 to 1) and its two texture coordinates.
/// Empty means there are none to keep.
pub fn generate_shared_vb_lods_with_attrs(
    positions: &[[f32; 3]],
    indices: &[u32],
    locked_vertices: &[bool],
    bone_ids: Option<&[[u8; 4]]>,
    attrs: &[[f32; 8]],
    ratios: &[f32],
) -> (Vec<u32>, Vec<LodRange3d>) {
    shared_vb_lods(
        positions,
        indices,
        locked_vertices,
        bone_ids,
        attrs,
        ratios,
        Policy::Listed,
    )
}

/// What the versions of a part are for, which decides from where they are shown.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Policy {
    /// A list that somebody wrote.
    Listed,
    /// The third and further versions wait until their error is about a pixel, and are left out when that is further away
    /// than a level can say.
    Automatic,
    /// For [`rigged_lods`], where every version waits for that.
    Rigged,
}

/// Simpler versions of a rigged mesh that a game makes, for `Renderer3d::set_rigged_lods`: the distance from which each
/// is shown, and its triangles between the positions of the mesh. `ratios` say how many of the triangles to keep, such as
/// 0.5 and 0.25. This takes a while, so call it once, while loading.
///
/// Positions only give way to others with the very same joints and weights, which move with them in every pose, so a mesh
/// whose weights all differ has no simpler version. Open edges stay, and so do colours and texture coordinates. The first
/// version is shown once the mesh is about 180 pixels across in a picture of 720 lines, each further one at half of that,
/// and all of them only where their error is under about a pixel.
pub fn rigged_lods(mesh: &RiggedMesh3d, ratios: &[f32]) -> Vec<(Fx, Vec<u32>)> {
    let data = mesh.mesh().data();
    let float = |v: Fx| v.0 as f32 / 65_536.0;
    let places = data.positions.iter();
    let places: Vec<_> = places.map(|p| [p.x, p.y, p.z].map(float)).collect();
    // A number for each way to share out the joints.
    let mut ways = BTreeMap::new();
    let way = |skin: &SkinWeights3d| {
        let next = ways.len() as u32;
        let way = ways.entry((skin.joints, skin.weights)).or_insert(next);
        way.to_le_bytes()
    };
    let bones: Vec<_> = mesh.skin().iter().map(way).collect();
    let attrs = |i: usize| {
        let color = data
            .colors
            .get(i)
            .map_or([255; 4], |c| [c.r, c.g, c.b, c.a]);
        let [r, g, b, a] = color.map(|v| f32::from(v) / 255.0);
        let uv = data.uvs.get(i).copied().unwrap_or_default();
        [r, g, b, a, float(uv.x), float(uv.y), 0.0, 0.0]
    };
    let attrs: Vec<_> = (0..places.len()).map(attrs).collect();
    let (free, bones) = (vec![false; places.len()], Some(bones.as_slice()));
    let (indices, levels) = shared_vb_lods(
        &places,
        &data.indices,
        &free,
        bones,
        &attrs,
        ratios,
        Policy::Rigged,
    );
    let list = |level: &LodRange3d| {
        let start = level.index_offset as usize;
        let own = &indices[start..start + level.index_count as usize];
        (level.min_distance_fx, own.to_vec())
    };
    levels.iter().skip(1).map(list).collect()
}

/// As [`generate_shared_vb_lods_with_attrs`], with the distances that `policy` asks for.
pub(crate) fn shared_vb_lods(
    positions: &[[f32; 3]],
    indices: &[u32],
    locked_vertices: &[bool],
    bone_ids: Option<&[[u8; 4]]>,
    attrs: &[[f32; 8]],
    ratios: &[f32],
    policy: Policy,
) -> (Vec<u32>, Vec<LodRange3d>) {
    assert_eq!(
        locked_vertices.len(),
        positions.len(),
        "locked_vertices length mismatch"
    );
    if let Some(b) = bone_ids {
        assert_eq!(b.len(), positions.len(), "bone_ids length mismatch");
    }
    let mut out = indices.to_vec();
    let mut lods = if indices.is_empty() {
        Vec::new()
    } else {
        vec![LodRange3d {
            index_offset: 0,
            index_count: indices.len() as u32,
            max_screen_error_px: 0,
            min_distance_fx: Fx::ZERO,
        }]
    };
    let targets = normalize_ratios(ratios);
    if indices.len() < 3 || positions.is_empty() || targets.is_empty() {
        return (out, lods);
    }

    let vc = positions.len();
    let pos: Vec<[f64; 3]> = positions.iter().map(|p| p.map(f64::from)).collect();
    let radius = bounding_radius(&pos);
    let tris: Vec<[u32; 3]> = indices
        .chunks_exact(3)
        .map(|c| [c[0], c[1], c[2]])
        .collect();
    let orig_tris = tris.len();
    let attrs = AttrQuadrics::new(&pos, &tris, attrs, radius);
    let attr_weight = radius * MAX_UV_SHIFT * radius * MAX_UV_SHIFT;
    let locked = locked_vertices.to_vec();
    let rigged = policy == Policy::Rigged;
    let limits = (attrs, attr_weight, 1.0);
    let mut st = Collapse::new(pos, tris, locked, bone_ids, !rigged, limits);

    let (mut prev_tris, mut prev_dist) = (orig_tris, Fx::ZERO);
    let mut rigged_distance = radius * 8.0;
    for ratio in targets {
        let target_tris = ((orig_tris as f64) * f64::from(ratio)).floor().max(1.0) as usize;
        st.collapse_until(target_tris);
        if st.live_tris >= prev_tris {
            continue;
        }
        // The renderer takes no more in one mesh.
        if rigged && out.len() + 3 * st.live_tris > GeneratedMesh3d::MAX_INDICES {
            continue;
        }
        let lod_idx = lods.len() as f64;
        let err_world = st.max_qem_err.sqrt();
        let err_px = if radius > 1e-6 {
            ((err_world / radius) * 64.0).ceil().max(lod_idx)
        } else {
            lod_idx
        };
        let mut distance = (err_world * 16.0 * lod_idx).max(radius * 4.0 * lod_idx);
        if rigged {
            distance = distance.max(rigged_distance);
            rigged_distance *= 2.0;
        }
        if rigged || (policy == Policy::Automatic && lods.len() > 2) {
            distance = distance.max(err_world * PIXEL_LINES);
            if distance >= f64::from(i16::MAX) || prev_dist.0 == i32::MAX {
                break;
            }
        }
        let min_d = fx_from_f64_clamped(distance);
        let min_distance_fx = Fx(min_d.0.max(prev_dist.0.saturating_add(1)));
        let raw: Vec<u32> = st.left().flatten().collect();
        let reordered = forsyth_reorder(&raw, vc);
        lods.push(LodRange3d {
            index_offset: out.len() as u32,
            index_count: reordered.len() as u32,
            max_screen_error_px: err_px.clamp(1.0, f64::from(u16::MAX)) as u16,
            min_distance_fx,
        });
        out.extend_from_slice(&reordered);
        prev_tris = st.live_tris;
        prev_dist = min_distance_fx;
    }
    (out, lods)
}

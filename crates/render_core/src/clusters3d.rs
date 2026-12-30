//! Picks which clusters of a large mesh a camera gets, so that detail falls with distance across one mesh.
//!
//! The choice depends only on the camera and the place of the mesh, never on an earlier frame. It is made once for each
//! group of clusters: either the ones the group was made from are drawn or the simpler ones it was made into. A group
//! that uses clusters of a group too coarse to show is too coarse as well, so exactly one version of every place is
//! drawn, whatever the rounding.

use crate::view3d::Box3;
use std::cmp::Ordering;
use std::ops::Range;

/// Clusters out of view are drawn when no more than this many indices of them lie between two that are in view, since
/// that costs less than another draw.
const JOIN: u32 = 1536;

/// Triangles that are drawn together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cluster {
    /// The group that was made simpler into this cluster.
    pub made_by: Option<u32>,
    /// The group that is drawn in place of this cluster and its neighbours from further away.
    pub used_by: Option<u32>,
    /// Where its indices are.
    pub first: u32,
    pub count: u32,
}

#[derive(Clone, Copy, Debug)]
struct Ball {
    middle: [f64; 3],
    radius: f64,
}

impl Ball {
    fn around(&self) -> Box3 {
        Box3 {
            middle: self.middle.map(|v| v as f32),
            half: [self.radius as f32; 3],
        }
    }
}

/// The clusters of one mesh with what is needed to choose among them.
#[derive(Clone, Debug)]
pub struct ClusterTree {
    /// For each group, from the smallest error to the largest: the error, where it is, and its share of `uses`.
    groups: Vec<(f64, Ball, Range<usize>)>,
    /// The clusters that each group replaces, group by group.
    uses: Vec<u32>,
    /// The clusters that nothing replaces.
    simplest: Vec<u32>,
    clusters: Vec<Cluster>,
    boxes: Vec<Box3>,
    /// Around all groups.
    whole: Ball,
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

impl ClusterTree {
    /// `errors` are those of the groups, rising. `clusters` are in the order of their indices, each made by an earlier
    /// group than the one that uses it. `None` when they are not.
    pub fn new(
        errors: &[f32],
        clusters: Vec<Cluster>,
        indices: &[u32],
        position: impl Fn(u32) -> [f32; 3],
    ) -> Option<ClusterTree> {
        let place = |c: &Cluster| {
            let own = indices.get(c.first as usize..c.first.checked_add(c.count)? as usize)?;
            Box3::around(own.iter().map(|&v| position(v)))
        };
        let boxes = clusters.iter().map(place).collect::<Option<_>>()?;
        Self::with_boxes(errors, clusters, boxes)
    }

    /// As [`ClusterTree::new`], with the box around each cluster.
    pub fn with_boxes(
        errors: &[f32],
        clusters: Vec<Cluster>,
        boxes: Vec<Box3>,
    ) -> Option<ClusterTree> {
        if boxes.len() != clusters.len() {
            return None;
        }
        let mut used: Vec<Vec<u32>> = vec![Vec::new(); errors.len()];
        let mut simplest = Vec::new();
        for (i, c) in (0..).zip(&clusters) {
            match c.used_by {
                Some(g) => used.get_mut(g as usize)?.push(i),
                None => simplest.push(i),
            }
            let before = c.used_by.unwrap_or(errors.len() as u32);
            if c.made_by.is_some_and(|g| g >= before) {
                return None;
            }
        }
        if !errors.is_sorted() {
            return None;
        }
        let (mut groups, mut uses) = (Vec::with_capacity(errors.len()), Vec::new());
        for (&error, used) in errors.iter().zip(used) {
            let around = used.iter().map(|&c| boxes[c as usize]).reduce(Box3::with)?;
            let start = uses.len();
            uses.extend(used);
            let ball = Ball {
                middle: around.middle.map(f64::from),
                radius: length(around.half.map(f64::from)),
            };
            groups.push((f64::from(error), ball, start..uses.len()));
        }
        let all = boxes.iter().copied().reduce(Box3::with)?;
        let middle = all.middle.map(f64::from);
        let reach = |(_, b, _): &(f64, Ball, Range<usize>)| {
            length([0, 1, 2].map(|k| b.middle[k] - middle[k])) + b.radius
        };
        let radius = groups.iter().map(reach).fold(0.0, f64::max);
        Some(ClusterTree {
            groups,
            uses,
            simplest,
            clusters,
            boxes,
            whole: Ball { middle, radius },
        })
    }

    /// The box around all clusters.
    pub fn around(&self) -> Option<Box3> {
        self.boxes.iter().copied().reduce(Box3::with)
    }

    /// Puts the numbers of the clusters to draw in `out`, in the order of their indices.
    pub fn pick(&self, camera: &DetailView, model: &[[f32; 4]; 4], out: &mut Vec<u32>) {
        self.pick_loaded(camera, model, |_| true, out);
    }

    /// As [`ClusterTree::pick`] when only some groups have the clusters that they replace `loaded`. Where those are
    /// missing, simpler ones are picked. The simplest have to be there always.
    pub fn pick_loaded(
        &self,
        camera: &DetailView,
        model: &[[f32; 4]; 4],
        loaded: impl Fn(u32) -> bool,
        out: &mut Vec<u32>,
    ) {
        out.clear();
        let place = Placed::new(camera, model);
        // Errors rise, so none before this is too coarse, even at the nearest point of the mesh.
        let whole = place.limit(&self.whole, true);
        let start = self.groups.partition_point(|g| whole.allows(g.0));
        // What a group replaces can be drawn only when the same is true of each group that uses what it was made into.
        // Those come later.
        let mut ready = vec![true; self.groups.len()];
        for (g, (_, _, uses)) in self.groups.iter().enumerate().skip(start).rev() {
            ready[g] &= loaded(g as u32);
            if !ready[g] {
                for &c in &self.uses[uses.clone()] {
                    if let Some(maker) = self.clusters[c as usize].made_by {
                        ready[maker as usize] = false;
                    }
                }
            }
        }
        let mut coarse = vec![false; self.groups.len()];
        let finest = |c: u32, coarse: &[bool]| {
            let maker = self.clusters[c as usize].made_by;
            maker.is_none_or(|g| !coarse[g as usize])
        };
        for (g, (error, ball, uses)) in self.groups.iter().enumerate().skip(start) {
            let uses = &self.uses[uses.clone()];
            coarse[g] = ready[g]
                && (uses.iter().any(|&c| !finest(c, &coarse))
                    || !place.limit(ball, false).allows(*error));
            if coarse[g] {
                out.extend(uses.iter().filter(|&&c| finest(c, &coarse)));
            }
        }
        out.extend(self.simplest.iter().filter(|&&c| finest(c, &coarse)));
        out.sort_unstable();
    }

    /// Tells `out` each group that is too coarse, whatever is loaded, with how much what it replaces is needed.
    pub fn wants(
        &self,
        camera: &DetailView,
        model: &[[f32; 4]; 4],
        shows: impl Fn(&Box3) -> bool,
        mut out: impl FnMut(u32, Need),
    ) {
        let place = Placed::new(camera, model);
        let whole = place.limit(&self.whole, true);
        let start = self.groups.partition_point(|g| whole.allows(g.0));
        let mut needs: Vec<Option<Need>> = vec![None; self.groups.len()];
        for (g, (error, ball, uses)) in self.groups.iter().enumerate().skip(start) {
            let uses = self.uses[uses.clone()].iter().map(|&c| c as usize);
            // What a finer group was made into has to be there first.
            let makers = uses.clone().filter_map(|c| self.clusters[c].made_by);
            let first = makers.filter_map(|g| needs[g as usize]).max();
            let limit = place.limit(ball, false);
            let own = (!limit.allows(*error)).then(|| Need {
                seen: shows(&ball.around()),
                error: limit.times(*error),
            });
            needs[g] = first.max(own);
            if let Some(need) = needs[g] {
                out(g as u32, need);
            }
        }
    }

    /// How often each cluster was made simpler: 0 for those of the full mesh, else one more than the highest of the
    /// clusters that its group replaced. Each time leaves about half of the triangles.
    pub fn levels(&self) -> Vec<u32> {
        let mut made: Vec<u32> = Vec::with_capacity(self.groups.len());
        let level = |made: &[u32], c: &Cluster| c.made_by.map_or(0, |g| made[g as usize]);
        for (_, _, uses) in &self.groups {
            let used = self.uses[uses.clone()].iter();
            let highest = used.map(|&c| level(&made, &self.clusters[c as usize]));
            made.push(highest.max().map_or(0, |most| most + 1));
        }
        self.clusters.iter().map(|c| level(&made, c)).collect()
    }

    /// Those of the `picked` clusters that `shows`, one by one: the number of each and its indices.
    pub fn each<'a>(
        &'a self,
        picked: &'a [u32],
        shows: impl Fn(&Box3) -> bool + 'a,
    ) -> impl Iterator<Item = (u32, Range<u32>)> + 'a {
        let seen = picked
            .iter()
            .filter(move |&&c| shows(&self.boxes[c as usize]));
        seen.map(|&c| {
            let Cluster { first, count, .. } = self.clusters[c as usize];
            (c, first..first + count)
        })
    }

    /// Joins the indices of the `picked` clusters that `shows` into as few ranges as make sense.
    pub fn ranges(&self, picked: &[u32], shows: impl Fn(&Box3) -> bool, out: &mut Vec<Range<u32>>) {
        let from = out.len();
        // Where the last picked cluster ends, and whether every cluster since the last range was picked too.
        let (mut end, mut unbroken) = (0, false);
        for &c in picked {
            let Cluster { first, count, .. } = self.clusters[c as usize];
            unbroken &= first == end;
            end = first + count;
            if shows(&self.boxes[c as usize]) {
                match out[from..].last_mut() {
                    Some(last) if unbroken && first - last.end <= JOIN => last.end = end,
                    _ => out.push(first..end),
                }
                unbroken = true;
            }
        }
    }
}

/// How much a picture needs finer clusters: more when they are in view, and more the larger the error looks without them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Need {
    pub seen: bool,
    /// How many times the error that is allowed.
    pub error: f64,
}

impl Eq for Need {}

impl Ord for Need {
    fn cmp(&self, other: &Need) -> Ordering {
        let errors = self.error.total_cmp(&other.error);
        self.seen.cmp(&other.seen).then(errors)
    }
}

impl PartialOrd for Need {
    fn partial_cmp(&self, other: &Need) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// What a camera needs to say how large an error looks.
#[derive(Clone, Copy, Debug)]
pub struct DetailView {
    /// The way it looks, or `None` when it is orthographic.
    forward: Option<[f64; 3]>,
    /// Pixels for each unit: at distance 1 in the middle of a perspective picture, or anywhere in an orthographic one.
    pixels: f64,
    /// The cosine of the angle from the middle of the picture to its corner.
    corner: f64,
    /// How many pixels an error may take.
    allowed: f64,
}

impl DetailView {
    /// From a camera's matrix (columns), relative to the camera's place, the size of its picture and the pixels that an
    /// error may take.
    pub fn new(view_proj: &[[f32; 4]; 4], size: [f32; 2], allowed: f32) -> DetailView {
        let row = |r: usize| [0, 1, 2].map(|k| f64::from(view_proj[k][r]));
        let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f64>();
        let deep = length(row(3));
        let forward = (deep > 1e-9).then(|| row(3).map(|v| v / deep));
        let (mut pixels, mut tangents) = (0.0f64, [0.0; 2]);
        for axis in 0..2 {
            let r = row(axis).map(|v| if deep > 1e-9 { v / deep } else { v });
            let aside = forward.map_or(0.0, |f| dot(r, f));
            let f = forward.unwrap_or_default();
            let zoom = length([0, 1, 2].map(|k| r[k] - aside * f[k]));
            pixels = pixels.max(zoom * f64::from(size[axis]) * 0.5);
            tangents[axis] = (1.0 + aside.abs()) / zoom;
        }
        DetailView {
            forward,
            pixels,
            corner: 1.0
                / (1.0
                    + dot(
                        [tangents[0], tangents[1], 0.0],
                        [tangents[0], tangents[1], 0.0],
                    ))
                .sqrt(),
            allowed: f64::from(allowed),
        }
    }
}

/// The largest error that is fine to show somewhere, as two factors that need no division.
struct Limit {
    pixels: f64,
    distance: f64,
}

impl Limit {
    /// Not a number is never allowed, which draws the full mesh.
    fn allows(&self, error: f64) -> bool {
        error * self.pixels <= self.distance
    }

    /// How many times too large an error is. One that is at no distance, or not a number, is endless.
    fn times(&self, error: f64) -> f64 {
        let times = error * self.pixels / self.distance;
        if times.is_nan() { f64::INFINITY } else { times }
    }
}

/// A mesh as a draw puts it in front of a camera.
struct Placed<'a> {
    camera: &'a DetailView,
    model: [[f64; 4]; 4],
    scale: f64,
}

impl Placed<'_> {
    fn new<'a>(camera: &'a DetailView, model: &[[f32; 4]; 4]) -> Placed<'a> {
        let m = model.map(|c| c.map(f64::from));
        let dot = |a: usize, b: usize| (0..3).map(|r| m[a][r] * m[b][r]).sum::<f64>();
        // Never less than the longest stretch, and exactly that when the axes are at right angles.
        let stretch = (0..3).map(|a| (0..3).map(|b| dot(a, b).abs()).sum::<f64>());
        Placed {
            camera,
            model: m,
            scale: stretch.fold(0.0, f64::max).sqrt(),
        }
    }

    fn limit(&self, ball: &Ball, anywhere: bool) -> Limit {
        let DetailView {
            forward,
            pixels,
            corner,
            allowed,
        } = *self.camera;
        let pixels = pixels * self.scale;
        let Some(forward) = forward else {
            return Limit {
                pixels,
                distance: allowed,
            };
        };
        let (m, c) = (&self.model, ball.middle);
        let at = [0, 1, 2].map(|r| m[3][r] + (0..3).map(|k| m[k][r] * c[k]).sum::<f64>());
        let (far, radius) = (length(at), ball.radius * self.scale);
        let near = (far - radius).max(0.0);
        // Away from the middle of the picture the same shift takes more pixels, by the square of the cosine. The ball's
        // outer edge is at the sum of two angles.
        let cosine = if anywhere || near <= 0.0 {
            corner
        } else {
            let (cos, sin) = (
                (0..3).map(|k| at[k] * forward[k]).sum::<f64>() / far,
                radius / far,
            );
            let across = (1.0 - cos * cos).max(0.0).sqrt();
            (cos * (1.0 - sin * sin).max(0.0).sqrt() - across * sin).max(corner)
        };
        Limit {
            pixels,
            distance: allowed * near * cosine * cosine,
        }
    }
}

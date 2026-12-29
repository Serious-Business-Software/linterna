//! Polygon A* search with deterministic ordering and partial results.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use fixed::{Fx, Vec2Fx, isqrt_u64};

use crate::geom::{Point, cross};
use crate::mesh::NavMesh;

/// A search budget in settled polygons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavLimits {
    /// Maximum polygons settled, including the start polygon.
    pub max_nodes: u32,
}

/// Why a navigation query could not start or finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathError {
    /// The start point is outside every polygon.
    StartOutside,
    /// The goal point is outside every polygon.
    GoalOutside,
    /// No polygon corridor connects the two points.
    Unreachable,
}

/// The polygon corridor found by A*, and whether it reaches the goal polygon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolygonPath {
    /// Polygon indices from start to goal, or to the closest reachable polygon on a limit.
    pub polygons: Vec<u32>,
    /// True when the last polygon contains the goal.
    pub complete: bool,
}

#[derive(Default)]
pub(crate) struct Search {
    cost: Vec<u64>,
    previous: Vec<Option<u32>>,
    open: BinaryHeap<Reverse<(u64, u64, u32)>>,
    touched: Vec<usize>,
}

impl NavMesh {
    /// Returns the first polygon containing the point, including its boundary.
    pub fn locate(&self, point: Point) -> Option<u32> {
        (0..self.polygons.len())
            .find(|&index| self.contains(index, point))
            .map(|index| index as u32)
    }

    pub(crate) fn contains(&self, index: usize, point: Point) -> bool {
        let polygon = &self.polygons[index];
        (0..polygon.vertices.len()).all(|edge| {
            let a = self.vertices[polygon.vertices[edge] as usize];
            let b = self.vertices[polygon.vertices[(edge + 1) % polygon.vertices.len()] as usize];
            cross(a, b, point) >= 0
        })
    }

    /// Finds a polygon corridor with A*, settling lower totals first and breaking ties by
    /// lower remaining estimate then lower polygon index.
    ///
    /// When `limits.max_nodes` is reached before the goal, the corridor ends at the settled
    /// polygon whose boundary is closest to the goal and `complete` is false.
    pub fn polygon_path(
        &self,
        start: Point,
        goal: Point,
        limits: NavLimits,
    ) -> Result<PolygonPath, PathError> {
        let start_polygon = self.locate(start).ok_or(PathError::StartOutside)?;
        let goal_polygon = if start == goal {
            start_polygon
        } else {
            self.locate(goal).ok_or(PathError::GoalOutside)?
        };
        self.search::<false>(
            start_polygon,
            goal_polygon,
            goal,
            limits,
            &mut Search::default(),
        )
    }

    pub(crate) fn search<const REUSE: bool>(
        &self,
        start_polygon: u32,
        goal_polygon: u32,
        goal: Point,
        limits: NavLimits,
        search: &mut Search,
    ) -> Result<PolygonPath, PathError> {
        if start_polygon == goal_polygon {
            return Ok(PolygonPath {
                polygons: vec![start_polygon],
                complete: true,
            });
        }
        let count = self.polygons.len();
        let Search {
            cost,
            previous,
            open,
            touched,
        } = search;
        cost.resize(count, u64::MAX);
        previous.resize(count, None);
        open.clear();
        // Reset discovered nodes, including those still queued on early exit.
        for i in touched.drain(..) {
            cost[i] = u64::MAX;
            previous[i] = None;
        }
        let h = estimate(self, start_polygon, goal);
        open.push(Reverse((h, h, start_polygon)));
        if REUSE {
            touched.push(start_polygon as usize);
        }
        cost[start_polygon as usize] = 0;
        let mut remaining = limits.max_nodes;
        let mut best: Option<(u128, u32)> = None;
        while let Some(Reverse((total, heuristic, at))) = open.pop() {
            let known = total - heuristic;
            if known != cost[at as usize] {
                continue;
            }
            if remaining == 0 {
                let (_, end) = best.unwrap_or((0, start_polygon));
                return Ok(PolygonPath {
                    polygons: corridor(previous, start_polygon, end),
                    complete: false,
                });
            }
            remaining -= 1;
            let goal_distance = closest_distance_sq(self, at, goal);
            if best.is_none_or(|(d, _)| (goal_distance, at) < (d, end_of(best))) {
                best = Some((goal_distance, at));
            }
            if at == goal_polygon {
                return Ok(PolygonPath {
                    polygons: corridor(previous, start_polygon, at),
                    complete: true,
                });
            }
            for next in &self.polygons[at as usize].neighbors {
                let Some(next) = *next else { continue };
                let step = distance(self, at, next);
                let candidate = known.saturating_add(step);
                if candidate < cost[next as usize] {
                    if REUSE && cost[next as usize] == u64::MAX {
                        touched.push(next as usize);
                    }
                    cost[next as usize] = candidate;
                    previous[next as usize] = Some(at);
                    let heuristic = estimate(self, next, goal);
                    open.push(Reverse((
                        candidate.saturating_add(heuristic),
                        heuristic,
                        next,
                    )));
                }
            }
        }
        Err(PathError::Unreachable)
    }
}

fn end_of(best: Option<(u128, u32)>) -> u32 {
    best.map(|(_, end)| end).unwrap_or(0)
}

fn corridor(previous: &[Option<u32>], start: u32, end: u32) -> Vec<u32> {
    let mut path = vec![end];
    let mut current = end;
    while current != start {
        match previous[current as usize] {
            Some(prev) => {
                path.push(prev);
                current = prev;
            }
            None => break,
        }
    }
    path.reverse();
    path
}

fn center(mesh: &NavMesh, polygon: u32) -> Point {
    let polygon = &mesh.polygons[polygon as usize];
    let count = polygon.vertices.len() as i64;
    let (mut x, mut y) = (0i64, 0i64);
    for &vertex in &polygon.vertices {
        let point = mesh.vertices[vertex as usize];
        x += i64::from(point.x.raw());
        y += i64::from(point.y.raw());
    }
    Vec2Fx::new(Fx((x / count) as i32), Fx((y / count) as i32))
}

fn length(a: Point, b: Point) -> u64 {
    let dx = i128::from(b.x.raw()) - i128::from(a.x.raw());
    let dy = i128::from(b.y.raw()) - i128::from(a.y.raw());
    let square = (dx * dx + dy * dy).min(i128::from(u64::MAX)) as u64;
    u64::from(isqrt_u64(square))
}

fn distance(mesh: &NavMesh, a: u32, b: u32) -> u64 {
    length(center(mesh, a), center(mesh, b))
}

fn estimate(mesh: &NavMesh, polygon: u32, goal: Point) -> u64 {
    length(center(mesh, polygon), goal)
}

fn closest_distance_sq(mesh: &NavMesh, polygon: u32, point: Point) -> u128 {
    let polygon = &mesh.polygons[polygon as usize];
    (0..polygon.vertices.len())
        .map(|edge| {
            let a = mesh.vertices[polygon.vertices[edge] as usize];
            let b = mesh.vertices[polygon.vertices[(edge + 1) % polygon.vertices.len()] as usize];
            let c = closest_on_segment(a, b, point);
            let dx = i128::from(c.x.raw()) - i128::from(point.x.raw());
            let dy = i128::from(c.y.raw()) - i128::from(point.y.raw());
            (dx * dx + dy * dy) as u128
        })
        .min()
        .unwrap_or(0)
}

/// Returns the closest point on the closed segment to `point`.
pub fn closest_on_segment(a: Point, b: Point, point: Point) -> Point {
    let dx = i128::from(b.x.raw()) - i128::from(a.x.raw());
    let dy = i128::from(b.y.raw()) - i128::from(a.y.raw());
    let length_sq = dx * dx + dy * dy;
    if length_sq == 0 {
        return a;
    }
    let px = i128::from(point.x.raw()) - i128::from(a.x.raw());
    let py = i128::from(point.y.raw()) - i128::from(a.y.raw());
    let dot = px * dx + py * dy;
    if dot <= 0 {
        return a;
    }
    if dot >= length_sq {
        return b;
    }
    Point::new(
        Fx((i128::from(a.x.raw()) + dot * dx / length_sq) as i32),
        Fx((i128::from(a.y.raw()) + dot * dy / length_sq) as i32),
    )
}

/// The closest point on a convex polygon's boundary to `point`.
pub fn closest_on_polygon(points: &[Point], point: Point) -> Point {
    let mut best = points[0];
    let mut best_sq = u128::MAX;
    for i in 0..points.len() {
        let candidate = closest_on_segment(points[i], points[(i + 1) % points.len()], point);
        let dx = i128::from(candidate.x.raw()) - i128::from(point.x.raw());
        let dy = i128::from(candidate.y.raw()) - i128::from(point.y.raw());
        let distance = (dx * dx + dy * dy) as u128;
        if distance < best_sq {
            best_sq = distance;
            best = candidate;
        }
    }
    best
}

/// The closest point on a mesh polygon to `point`, inside or on its boundary.
pub fn closest_on_mesh_polygon(mesh: &NavMesh, polygon: u32, point: Point) -> Point {
    let points: Vec<Point> = mesh.polygons[polygon as usize]
        .vertices
        .iter()
        .map(|&i| mesh.vertices[i as usize])
        .collect();
    if inside_convex(&points, point) {
        point
    } else {
        closest_on_polygon(&points, point)
    }
}

fn inside_convex(points: &[Point], point: Point) -> bool {
    (0..points.len()).all(|i| cross(points[i], points[(i + 1) % points.len()], point) >= 0)
}

/// A string-pulled path in world space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavPath {
    /// Waypoints from the start to the goal, or to the closest reachable point.
    pub points: Vec<Point>,
    /// True when the last point is the requested goal.
    pub complete: bool,
}

impl NavMesh {
    /// Finds the shortest corridor path from `start` to `goal` and string-pulls it.
    ///
    /// A search limit returns an incomplete path ending at the closest reachable point. A start
    /// or goal outside the mesh, or a goal in a disconnected polygon, returns `PathError`.
    pub fn find_path(
        &self,
        start: Point,
        goal: Point,
        limits: NavLimits,
    ) -> Result<NavPath, PathError> {
        let corridor = self.polygon_path(start, goal, limits)?;
        self.string_pull(start, goal, corridor, None)
    }

    pub(crate) fn string_pull(
        &self,
        start: Point,
        goal: Point,
        corridor: PolygonPath,
        index: Option<&PortalIndex>,
    ) -> Result<NavPath, PathError> {
        let last = *corridor.polygons.last().unwrap_or(&0);
        let endpoint = if corridor.complete {
            goal
        } else {
            closest_on_mesh_polygon(self, last, goal)
        };
        let mut portals = match index {
            Some(index) => index.crossings(self, &corridor.polygons, endpoint),
            None => self.corridor_portals(&corridor.polygons, endpoint),
        };
        portals.push((endpoint, endpoint));
        Ok(NavPath {
            points: funnel(start, &portals),
            complete: corridor.complete,
        })
    }

    fn corridor_portals(&self, path: &[u32], endpoint: Point) -> Vec<(Point, Point)> {
        if path.len() < 2 {
            return Vec::with_capacity(1);
        }
        // A* predecessors form a simple path. Index each polygon once so each
        // portal can be routed directly to its crossing in either direction.
        let mut position = vec![usize::MAX; self.polygons.len()];
        for (i, &polygon) in path.iter().enumerate() {
            position[polygon as usize] = i;
        }
        let mut sides = Vec::with_capacity(path.len());
        sides.resize(path.len() - 1, (endpoint, endpoint));
        let mut lengths = vec![None; sides.len()];
        for portal in &self.portals {
            let Some(&from) = position.get(portal.from_polygon as usize) else {
                continue;
            };
            let Some(&to) = position.get(portal.to_polygon as usize) else {
                continue;
            };
            if from.abs_diff(to) != 1 {
                continue;
            }
            let slot = from.min(to);
            consider(
                self,
                portal,
                from < to,
                &mut lengths[slot],
                &mut sides[slot],
            );
        }
        sides
    }
}

fn consider(
    mesh: &NavMesh,
    portal: &crate::Portal,
    forward: bool,
    longest: &mut Option<u128>,
    side: &mut (Point, Point),
) {
    let (left, right) = if forward {
        (portal.from, portal.to)
    } else {
        (portal.to, portal.from)
    };
    let a = mesh.vertices[left as usize];
    let b = mesh.vertices[right as usize];
    let dx = i128::from(a.x.raw()) - i128::from(b.x.raw());
    let dy = i128::from(a.y.raw()) - i128::from(b.y.raw());
    let length = (dx * dx + dy * dy) as u128;
    // Keep the first portal on equal lengths, including zero-length edges.
    if longest.is_none_or(|longest| length > longest) {
        *longest = Some(length);
        *side = (a, b);
    }
}

// Chain portal indices by the lower polygon ID. Prepending in reverse
// keeps the mesh order for equal lengths without sorting or per-list allocations.
pub(crate) struct PortalIndex {
    first: Vec<usize>,
    next: Vec<usize>,
}
impl PortalIndex {
    pub(crate) fn new(mesh: &NavMesh) -> Self {
        let mut first = vec![usize::MAX; mesh.polygons.len()];
        let mut next = vec![usize::MAX; mesh.portals.len()];
        for (i, p) in mesh.portals.iter().enumerate().rev() {
            if let Some(head) = first.get_mut(p.from_polygon.min(p.to_polygon) as usize) {
                next[i] = *head;
                *head = i;
            }
        }
        Self { first, next }
    }
    fn crossings(&self, mesh: &NavMesh, path: &[u32], endpoint: Point) -> Vec<(Point, Point)> {
        let mut sides = Vec::with_capacity(path.len());
        for pair in path.windows(2) {
            let mut side = (endpoint, endpoint);
            let mut longest = None;
            let mut i = self.first[pair[0].min(pair[1]) as usize];
            while let Some(p) = mesh.portals.get(i) {
                if p.from_polygon.max(p.to_polygon) == pair[0].max(pair[1]) {
                    consider(mesh, p, p.from_polygon == pair[0], &mut longest, &mut side);
                }
                i = self.next[i];
            }
            sides.push(side);
        }
        sides
    }
}

fn triarea2(a: Point, b: Point, c: Point) -> i128 {
    let abx = i128::from(b.x.raw()) - i128::from(a.x.raw());
    let aby = i128::from(b.y.raw()) - i128::from(a.y.raw());
    let acx = i128::from(c.x.raw()) - i128::from(a.x.raw());
    let acy = i128::from(c.y.raw()) - i128::from(a.y.raw());
    abx * acy - aby * acx
}

fn funnel(start: Point, portals: &[(Point, Point)]) -> Vec<Point> {
    let mut path = vec![start];
    let mut apex = start;
    let mut left = start;
    let mut right = start;
    let mut left_index = 0;
    let mut right_index = 0;
    let mut i = 0;
    while i < portals.len() {
        let (next_left, next_right) = portals[i];
        if triarea2(apex, right, next_right) <= 0 {
            if apex == right || triarea2(apex, left, next_right) > 0 {
                right = next_right;
                right_index = i;
            } else {
                path.push(left);
                apex = left;
                let apex_index = left_index;
                left = apex;
                right = apex;
                left_index = apex_index;
                right_index = apex_index;
                i = apex_index + 1;
                continue;
            }
        }
        if triarea2(apex, left, next_left) >= 0 {
            if apex == left || triarea2(apex, right, next_left) < 0 {
                left = next_left;
                left_index = i;
            } else {
                path.push(right);
                apex = right;
                let apex_index = right_index;
                left = apex;
                right = apex;
                left_index = apex_index;
                right_index = apex_index;
                i = apex_index + 1;
                continue;
            }
        }
        i += 1;
    }
    let goal = portals.last().map(|(left, _)| *left).unwrap_or(start);
    if path.last() != Some(&goal) {
        path.push(goal);
    }
    path
}

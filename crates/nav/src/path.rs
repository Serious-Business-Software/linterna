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

impl NavMesh {
    /// Returns the first polygon containing the point, including its boundary.
    pub fn locate(&self, point: Point) -> Option<u32> {
        (0..self.polygons.len())
            .find(|&index| {
                let polygon = &self.polygons[index];
                (0..polygon.vertices.len()).all(|edge| {
                    let a = self.vertices[polygon.vertices[edge] as usize];
                    let b = self.vertices
                        [polygon.vertices[(edge + 1) % polygon.vertices.len()] as usize];
                    cross(a, b, point) >= 0
                })
            })
            .map(|index| index as u32)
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
        let goal_polygon = self.locate(goal).ok_or(PathError::GoalOutside)?;
        if start_polygon == goal_polygon {
            return Ok(PolygonPath {
                polygons: vec![start_polygon],
                complete: true,
            });
        }
        let count = self.polygons.len();
        let mut cost = vec![u64::MAX; count];
        let mut previous: Vec<Option<u32>> = vec![None; count];
        let mut open = BinaryHeap::from([Reverse((
            estimate(self, start_polygon, goal),
            estimate(self, start_polygon, goal),
            start_polygon,
        ))]);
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
                    polygons: corridor(&previous, start_polygon, end),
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
                    polygons: corridor(&previous, start_polygon, at),
                    complete: true,
                });
            }
            for next in &self.polygons[at as usize].neighbors {
                let Some(next) = *next else { continue };
                let step = distance(self, at, next);
                let candidate = known.saturating_add(step);
                if candidate < cost[next as usize] {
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

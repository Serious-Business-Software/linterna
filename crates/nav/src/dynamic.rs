//! Temporary box and polygon obstacles cut into a navigation mesh.

use fixed::Fx;

use crate::geom::{NavError, Point, polygon_area2};
use crate::mesh::NavMesh;
use crate::offset::shrink_polygons;

/// The static boundary, holes and clearance that a dynamic mesh is rebuilt from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavSource {
    /// Outer walkable boundary.
    pub outer: Vec<Point>,
    /// Permanent obstacle holes.
    pub holes: Vec<Vec<Point>>,
    /// Agent clearance applied to every boundary.
    pub radius: Fx,
}

impl NavSource {
    /// Creates a source with no clearance.
    pub fn new(outer: &[Point], holes: &[Vec<Point>]) -> Self {
        Self {
            outer: outer.to_vec(),
            holes: holes.to_vec(),
            radius: Fx::ZERO,
        }
    }

    /// Sets the agent clearance.
    pub fn with_radius(mut self, radius: Fx) -> Self {
        self.radius = radius;
        self
    }

    /// Builds a mesh from this source and the given temporary obstacle loops.
    pub fn build(&self, obstacles: &[Vec<Point>]) -> Result<NavMesh, NavError> {
        let mut holes = self.holes.clone();
        holes.extend(obstacles.iter().cloned());
        let (outer, holes) = shrink_polygons(&self.outer, &holes, self.radius)?;
        NavMesh::from_polygons(&outer, &holes)
    }
}

/// A navigation mesh whose temporary obstacles can be added and removed by handle.
///
/// The mesh is rebuilt from its [`NavSource`] whenever an obstacle changes, in the same order,
/// so its polygons and portals are exactly those of a full rebuild with the active obstacles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynamicNavMesh {
    source: NavSource,
    obstacles: Vec<Option<Vec<Point>>>,
    mesh: NavMesh,
}

impl DynamicNavMesh {
    /// Builds an empty-overlay mesh from a source.
    pub fn new(source: NavSource) -> Result<Self, NavError> {
        let mesh = source.build(&[])?;
        Ok(Self {
            source,
            obstacles: Vec::new(),
            mesh,
        })
    }

    /// The current mesh.
    pub fn mesh(&self) -> &NavMesh {
        &self.mesh
    }

    /// The source that full rebuilds use.
    pub fn source(&self) -> &NavSource {
        &self.source
    }

    /// Number of obstacle handles ever allocated, including removed ones.
    pub fn handle_count(&self) -> usize {
        self.obstacles.len()
    }

    /// Adds a polygon obstacle and returns its stable handle.
    ///
    /// The obstacle must be a simple polygon inside the outer boundary and clear of the
    /// permanent holes. An invalid obstacle leaves the mesh unchanged.
    pub fn add_obstacle(&mut self, obstacle: &[Point]) -> Result<u32, NavError> {
        if obstacle.len() < 3 {
            return Err(NavError::TooFewVertices);
        }
        let area = polygon_area2(obstacle);
        if area == 0 {
            return Err(NavError::Degenerate);
        }
        let mut overlay: Vec<Vec<Point>> = self.active_obstacles();
        overlay.push(obstacle.to_vec());
        let mesh = self.source.build(&overlay)?;
        let handle = u32::try_from(self.obstacles.len()).map_err(|_| NavError::OutOfRange)?;
        self.obstacles.push(Some(obstacle.to_vec()));
        self.mesh = mesh;
        Ok(handle)
    }

    /// Adds an axis-aligned box obstacle from two opposite corners.
    pub fn add_box(&mut self, a: Point, b: Point) -> Result<u32, NavError> {
        let min_x = a.x.raw().min(b.x.raw());
        let max_x = a.x.raw().max(b.x.raw());
        let min_y = a.y.raw().min(b.y.raw());
        let max_y = a.y.raw().max(b.y.raw());
        if min_x == max_x || min_y == max_y {
            return Err(NavError::Degenerate);
        }
        let point = |x: i32, y: i32| Point::new(Fx(x), Fx(y));
        let box_loop = [
            point(min_x, min_y),
            point(max_x, min_y),
            point(max_x, max_y),
            point(min_x, max_y),
        ];
        self.add_obstacle(&box_loop)
    }

    /// Removes an obstacle by handle and returns whether it was active.
    pub fn remove_obstacle(&mut self, handle: u32) -> Result<bool, NavError> {
        let index = handle as usize;
        let Some(slot) = self.obstacles.get_mut(index) else {
            return Ok(false);
        };
        if slot.take().is_none() {
            return Ok(false);
        }
        let mesh = self.source.build(&self.active_obstacles())?;
        self.mesh = mesh;
        Ok(true)
    }

    /// Rebuilds the mesh from the source and every active obstacle.
    pub fn rebuild(&mut self) -> Result<(), NavError> {
        self.mesh = self.source.build(&self.active_obstacles())?;
        Ok(())
    }

    /// The active obstacle loops, in handle order.
    pub fn active_obstacles(&self) -> Vec<Vec<Point>> {
        self.obstacles
            .iter()
            .filter_map(|obstacle| obstacle.clone())
            .collect()
    }
}

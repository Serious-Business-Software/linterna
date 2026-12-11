use crate::{
    Angle, ConvexShape, Fx, PhysicsConfig, PhysicsError, PhysicsLimits, Pose, SleepSettings,
    SolverSettings, Vec2Fx, WorldPos,
};
use fixed::{CHUNK_MASK, CHUNK_SHIFT};

/// The largest `max_polygon_vertices` any configuration accepts.
pub(crate) const POLYGON_VERTEX_CEILING: u32 = 64;
impl Default for PhysicsConfig {
    fn default() -> Self {
        Self {
            tick_hz: 60,
            origin: WorldPos::default(),
            gravity: Vec2Fx::new(Fx::ZERO, Fx::from_int(-10)),
            limits: PhysicsLimits {
                scene_extent: Fx::from_int(16_384),
                max_motion: Fx::from_int(64),
                max_query: Fx::from_int(256),
                max_shape_extent: Fx::from_int(128),
                max_bodies: 4096,
                max_colliders: 8192,
                max_joints: 4096,
                max_polygon_vertices: 16,
                max_tile_cells: 65_536,
                max_commands: 16_384,
                max_checkpoint_bytes: 16 * 1024 * 1024,
            },
            solver: SolverSettings {
                iterations: 8,
                position_iterations: 4,
                ccd_budget: 64,
                contact_slop: Fx(64),
            },
            sleep: SleepSettings {
                linear_threshold: Fx(256),
                angular_threshold: Fx(256),
                consecutive_ticks: 30,
            },
        }
    }
}

impl PhysicsConfig {
    pub fn validate(&self) -> Result<Self, PhysicsError> {
        let edge = self.limits.scene_extent;
        let positive = |n, max| n > Fx::ZERO && n <= max;
        let bounded = |n, max| (1..=max).contains(&n);
        if !positive(edge, Fx::from_int(16_384))
            || !positive(self.limits.max_motion, Fx::from_int(64).min(edge))
            || !positive(self.limits.max_query, edge)
            || !positive(self.limits.max_shape_extent, edge)
            || !bounded(self.tick_hz, 1_000)
            || !bounded(self.limits.max_bodies, 1_000_000)
            || !bounded(self.limits.max_colliders, 1_000_000)
            || !bounded(self.limits.max_joints, 1_000_000)
            || !(3..=POLYGON_VERTEX_CEILING).contains(&self.limits.max_polygon_vertices)
            || !bounded(self.limits.max_tile_cells, 1_000_000)
            || !bounded(self.limits.max_commands, 1_000_000)
            || !bounded(self.limits.max_checkpoint_bytes, 64 * 1024 * 1024)
            || !bounded(self.solver.iterations, 256)
            || !bounded(self.solver.position_iterations, 256)
            || !bounded(self.solver.ccd_budget, 65_536)
            || !(Fx::ZERO..=self.limits.max_motion).contains(&self.solver.contact_slop)
            || !bounded(self.sleep.consecutive_ticks, 1_000_000)
            || self.sleep.linear_threshold < Fx::ZERO
            || self.sleep.angular_threshold < Fx::ZERO
        {
            return Err(PhysicsError::InvalidValue("physics profile bounds"));
        }
        self.validate_velocity(self.gravity, Fx::ZERO)?;
        Ok(Self {
            origin: checked_rebase(self.origin)?,
            ..self.clone()
        })
    }

    pub fn relative_raw(&self, position: WorldPos) -> Result<[i64; 2], PhysicsError> {
        let origin = absolute_raw(checked_rebase(self.origin)?);
        let raw = absolute_raw(checked_rebase(position)?);
        let delta = std::array::from_fn(|axis| raw[axis] - origin[axis]);
        self.check_scene(delta)?;
        Ok(delta)
    }

    pub(crate) fn check_scene(&self, delta: [i64; 2]) -> Result<(), PhysicsError> {
        let max = i64::from(self.limits.scene_extent.raw());
        require(
            delta.into_iter().all(|v| (-max..=max).contains(&v)),
            "scene extent",
        )
    }

    pub(crate) fn validate_velocity(
        &self,
        linear: Vec2Fx,
        angular: Fx,
    ) -> Result<(), PhysicsError> {
        let ticks = i64::from(self.tick_hz);
        require(
            within_length(linear, i64::from(self.limits.max_motion.raw()) * ticks)
                && i64::from(angular.raw()).abs() <= i64::from(Fx::ONE.raw()) * ticks,
            "velocity per tick",
        )
    }

    pub fn validate_pose(&self, pose: Pose) -> Result<Pose, PhysicsError> {
        self.relative_raw(pose.position)?;
        Ok(Pose {
            position: checked_rebase(pose.position)?,
            ..pose
        })
    }

    pub fn validate_query(&self, start: WorldPos, delta: Vec2Fx) -> Result<WorldPos, PhysicsError> {
        require(
            within_length(delta, i64::from(self.limits.max_query.raw())),
            "query length",
        )?;
        let [x, y] = self.relative_raw(start)?;
        let displaced = |raw, step: Fx| raw + i64::from(step.raw());
        self.check_scene([displaced(x, delta.x), displaced(y, delta.y)])?;
        checked_rebase(start)
    }

    pub fn validate_shape_cast(
        &self,
        shape: &ConvexShape,
        start: Pose,
        delta: Vec2Fx,
    ) -> Result<Pose, PhysicsError> {
        self.validate_shape(shape)?;
        if matches!(shape, ConvexShape::Aabb { .. }) && start.rotation != Angle(0) {
            return Err(PhysicsError::InvalidValue("AABB rotation"));
        }
        Ok(Pose {
            position: self.validate_query(start.position, delta)?,
            ..start
        })
    }

    pub fn validate_shape(&self, shape: &ConvexShape) -> Result<(), PhysicsError> {
        let extent = self.limits.max_shape_extent;
        let positive = |v| v > Fx::ZERO && v <= extent;
        let valid = match shape {
            ConvexShape::Circle { radius } => positive(*radius),
            ConvexShape::Aabb { half_extents } | ConvexShape::Box { half_extents } => {
                positive(half_extents.x) && positive(half_extents.y)
            }
            ConvexShape::Capsule {
                half_segment,
                radius,
            } => {
                positive(*half_segment)
                    && positive(*radius)
                    && i64::from(half_segment.raw()) + i64::from(radius.raw())
                        <= i64::from(extent.raw())
            }
            ConvexShape::Polygon { vertices } => {
                (3..=self.limits.max_polygon_vertices as usize).contains(&vertices.len())
                    && vertices.iter().all(|&v| within_axes(v, extent))
                    && convex_hull(vertices)
            }
        };
        if valid {
            Ok(())
        } else {
            Err(PhysicsError::InvalidValue("convex shape"))
        }
    }
}

pub fn checked_rebase(mut position: WorldPos) -> Result<WorldPos, PhysicsError> {
    for axis in 0..2 {
        let raw = position.local[axis].raw();
        position.chunk[axis] = position.chunk[axis]
            .checked_add(raw >> CHUNK_SHIFT)
            .ok_or(PhysicsError::LimitExceeded("position rebase"))?;
        position.local[axis] = Fx(raw & CHUNK_MASK);
    }
    Ok(position)
}

pub(crate) fn absolute_raw(position: WorldPos) -> [i64; 2] {
    std::array::from_fn(|axis| {
        (i64::from(position.chunk[axis]) << CHUNK_SHIFT) + i64::from(position.local[axis].raw())
    })
}

pub(crate) fn within_length(v: Vec2Fx, max: i64) -> bool {
    max >= 0 && i128::from(v.length_sq_raw()) <= i128::from(max) * i128::from(max)
}

pub(crate) fn within_axes(v: Vec2Fx, extent: Fx) -> bool {
    [v.x, v.y]
        .into_iter()
        .all(|c| c.raw().unsigned_abs() <= extent.raw() as u32)
}

pub(crate) fn require(valid: bool, rule: &'static str) -> Result<(), PhysicsError> {
    if valid {
        Ok(())
    } else {
        Err(PhysicsError::LimitExceeded(rule))
    }
}

fn convex_hull(vertices: &[Vec2Fx]) -> bool {
    let key = |v: Vec2Fx| (v.x.raw(), v.y.raw());
    if vertices[1..].iter().any(|&v| key(v) <= key(vertices[0])) {
        return false;
    }
    let difference = |a: Fx, b: Fx| i128::from(b.raw()) - i128::from(a.raw());
    vertices.iter().enumerate().all(|(i, a)| {
        let j = (i + 1) % vertices.len();
        let b = vertices[j];
        let dx = difference(a.x, b.x);
        let dy = difference(a.y, b.y);
        vertices.iter().enumerate().all(|(k, c)| {
            k == i || k == j || dx * difference(a.y, c.y) - dy * difference(a.x, c.x) > 0
        })
    })
}

pub(crate) mod raw_fx {
    use crate::Fx;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(value: &Fx, serializer: S) -> Result<S::Ok, S::Error> {
        value.raw().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Fx, D::Error> {
        i32::deserialize(deserializer).map(Fx)
    }
}

pub(crate) mod raw_vec {
    use crate::{Fx, Vec2Fx};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(value: &Vec2Fx, serializer: S) -> Result<S::Ok, S::Error> {
        [value.x.raw(), value.y.raw()].serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec2Fx, D::Error> {
        let [x, y] = <[i32; 2]>::deserialize(deserializer)?;
        Ok(Vec2Fx::new(Fx(x), Fx(y)))
    }
}

pub(crate) mod raw_pos {
    use crate::{Fx, WorldPos, checked_rebase};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Deserialize, Serialize)]
    struct Position {
        chunk: [i32; 2],
        local: [i32; 2],
    }

    pub fn serialize<S: Serializer>(value: &WorldPos, serializer: S) -> Result<S::Ok, S::Error> {
        let value = checked_rebase(*value).map_err(serde::ser::Error::custom)?;
        Position {
            chunk: value.chunk,
            local: value.local.map(Fx::raw),
        }
        .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<WorldPos, D::Error> {
        let Position { chunk, local } = Position::deserialize(deserializer)?;
        checked_rebase(WorldPos {
            chunk,
            local: local.map(Fx),
        })
        .map_err(serde::de::Error::custom)
    }
}

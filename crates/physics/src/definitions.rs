use crate::commands::contains_tile;
use crate::config::{absolute_raw, require, within_axes};
use crate::math::sin_cos;
use crate::types::SegmentParts;
use crate::*;

impl PhysicsConfig {
    pub fn validate_body(&self, mut body: BodyDef) -> Result<BodyDef, PhysicsError> {
        body.pose = self.validate_pose(body.pose)?;
        if let BodyKind::Dynamic { mass, inertia, .. } = body.kind {
            valid(
                mass > Fx::ZERO && inertia > Fx::ZERO,
                "dynamic mass or inertia",
            )?;
            self.validate_velocity(body.velocity.linear, body.velocity.angular)?;
        } else {
            valid(
                body.velocity == Velocity::default(),
                "initial non-dynamic velocity",
            )?;
        }
        Ok(body)
    }

    pub fn validate_collider(
        &self,
        collider: &ColliderDef,
        owner: BodyDef,
    ) -> Result<(), PhysicsError> {
        if let Some(parts) = collider.shape.segment_parts() {
            return self.validate_segments(collider, owner, parts);
        }
        valid(
            within_axes(collider.local_pose.offset, self.limits.max_shape_extent),
            "collider offset",
        )?;
        valid(
            collider.material.friction >= Fx::ZERO
                && (Fx::ZERO..=Fx::ONE).contains(&collider.material.restitution),
            "material",
        )?;
        if let ColliderKind::OneWay { local_normal } = collider.kind {
            valid(
                matches!(owner.kind, BodyKind::Kinematic | BodyKind::Static)
                    && matches!(collider.shape, ColliderShape::Convex(_))
                    && is_unit(local_normal),
                "one-way collider",
            )?;
        }
        match &collider.shape {
            ColliderShape::Convex(shape) => {
                valid(
                    !matches!(shape, ConvexShape::Aabb { .. })
                        || collider.local_pose.rotation == Angle(0),
                    "AABB rotation",
                )?;
                self.validate_shape(shape)
            }
            ColliderShape::TileMap { bounds, solid } => {
                valid(
                    owner.kind == BodyKind::Static
                        && owner.pose.rotation == Angle(0)
                        && self.relative_raw(owner.pose.position)? == [0, 0]
                        && collider.local_pose == LocalPose::default(),
                    "tile map pose",
                )?;
                self.validate_tiles(*bounds, solid)
            }
            ColliderShape::Edge(_) | ColliderShape::Chain(_) => Ok(()),
        }
    }

    /// Edges and chains: static or kinematic owners, solid, point and segment limits, ghosts only
    /// when one-sided, and every placed point inside the scene extent.
    fn validate_segments(
        &self,
        collider: &ColliderDef,
        owner: BodyDef,
        (points, closed, ghost, sided, first): SegmentParts<'_>,
    ) -> Result<(), PhysicsError> {
        valid(
            matches!(owner.kind, BodyKind::Static | BodyKind::Kinematic),
            "edge or chain owner",
        )?;
        valid(collider.kind == ColliderKind::Solid, "edge or chain kind")?;
        let least = if closed { 3 } else { 2 };
        valid(
            (least..=MAX_CHAIN_POINTS).contains(&points.len()),
            "chain points",
        )?;
        valid(
            ghost == [None, None] || (sided == Sidedness::One && !closed),
            "edge or chain ghosts",
        )?;
        let segments = if closed {
            points.len()
        } else {
            points.len() - 1
        };
        valid(
            u64::from(first) + segments as u64 - 1 <= u64::from(u32::MAX),
            "chain segment index",
        )?;
        let extent = i64::from(self.limits.max_shape_extent.raw());
        for i in 0..segments {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            let d = [
                i64::from(b.x.raw()) - i64::from(a.x.raw()),
                i64::from(b.y.raw()) - i64::from(a.y.raw()),
            ];
            valid(
                d != [0, 0] && d.iter().all(|v| v.abs() <= extent),
                "edge or chain segment",
            )?;
        }
        self.check_segment_points(collider, owner.pose)
    }

    /// Every point of an edge or chain collider, ghosts included, placed at the owner's `pose`, lies
    /// inside the scene extent. Other shapes always pass.
    pub(crate) fn check_segment_points(
        &self,
        collider: &ColliderDef,
        pose: Pose,
    ) -> Result<(), PhysicsError> {
        let Some((points, _, ghost, _, _)) = collider.shape.segment_parts() else {
            return Ok(());
        };
        let body = self.relative_raw(pose.position)?;
        let (sin, cos) = sin_cos(pose.rotation);
        let (sin_local, cos_local) =
            sin_cos(pose.rotation.wrapping_add(collider.local_pose.rotation));
        let rotate = |v: Vec2Fx, sin: Fx, cos: Fx| {
            let (x, y) = (i64::from(v.x.raw()), i64::from(v.y.raw()));
            let (s, c) = (i64::from(sin.raw()), i64::from(cos.raw()));
            [(x * c - y * s) >> 16, (x * s + y * c) >> 16]
        };
        let offset = rotate(collider.local_pose.offset, sin, cos);
        for &point in points.iter().chain(ghost.iter().flatten()) {
            let placed = rotate(point, sin_local, cos_local);
            let at = [0, 1].map(|axis| body[axis] + offset[axis] + placed[axis]);
            self.check_scene(at)
                .map_err(|_| PhysicsError::InvalidValue("edge or chain scene extent"))?;
        }
        Ok(())
    }

    fn validate_tiles(&self, bounds: TileRect, solid: &[TileCoord]) -> Result<(), PhysicsError> {
        let [width, height] = bounds.size.map(u64::from);
        let cells = width * height;
        require(
            cells > 0
                && cells <= u64::from(self.limits.max_tile_cells)
                && solid.len() <= cells as usize,
            "tile rectangle area",
        )?;
        let start = [i64::from(bounds.min.x), i64::from(bounds.min.y)];
        let end = [start[0] + width as i64, start[1] + height as i64];
        require(
            end.iter().all(|&axis| axis <= i64::from(i32::MAX) + 1),
            "tile coordinate range",
        )?;
        let origin = absolute_raw(checked_rebase(self.origin)?);
        let relative = |point: [i64; 2]| {
            std::array::from_fn(|i| point[i] * i64::from(Fx::ONE.raw()) - origin[i])
        };
        self.check_scene(relative(start))?;
        self.check_scene(relative(end))?;
        valid(
            solid.windows(2).all(|pair| pair[0] < pair[1])
                && solid.iter().all(|&tile| contains_tile(bounds, tile)),
            "tile occupancy",
        )
    }

    pub fn validate_joint(&self, joint: &JointDef) -> Result<(), PhysicsError> {
        let extent = self.limits.max_shape_extent;
        valid(
            joint.bodies[0] != joint.bodies[1]
                && joint
                    .anchors
                    .iter()
                    .all(|&anchor| within_axes(anchor, extent)),
            "joint anchors",
        )?;
        match joint.kind {
            JointKind::Distance { length } => valid(
                (Fx::ZERO..=self.limits.max_query).contains(&length),
                "joint length",
            ),
            JointKind::Prismatic {
                local_axis_a,
                travel,
                ..
            } => valid(
                is_unit(local_axis_a)
                    && travel.is_none_or(|[min, max]| {
                        min <= max
                            && min >= self.limits.max_query.neg()
                            && max <= self.limits.max_query
                    }),
                "prismatic joint axis or travel",
            ),
            JointKind::Revolute | JointKind::Weld { .. } => Ok(()),
        }
    }

    pub(crate) fn validate_impulse(
        &self,
        kind: BodyKind,
        linear: Vec2Fx,
        angular: Fx,
    ) -> Result<(), PhysicsError> {
        let BodyKind::Dynamic { mass, inertia, .. } = kind else {
            return Err(PhysicsError::InvalidCommand("impulse on non-dynamic body"));
        };
        let quotient = |value: Fx, divisor: Fx| {
            let wide = i64::from(value.raw()) * i64::from(Fx::ONE.raw()) / i64::from(divisor.raw());
            i32::try_from(wide)
                .map(Fx)
                .map_err(|_| PhysicsError::LimitExceeded("impulse velocity"))
        };
        self.validate_velocity(
            Vec2Fx::new(quotient(linear.x, mass)?, quotient(linear.y, mass)?),
            quotient(angular, inertia)?,
        )
    }
}

fn is_unit(vector: Vec2Fx) -> bool {
    vector.length_raw().abs_diff(Fx::ONE.raw() as u32) <= 1
}

fn valid(condition: bool, name: &'static str) -> Result<(), PhysicsError> {
    if condition {
        Ok(())
    } else {
        Err(PhysicsError::InvalidValue(name))
    }
}

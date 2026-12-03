use crate::commands::contains_tile;
use crate::config::{absolute_raw, require, within_axes};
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
        }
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

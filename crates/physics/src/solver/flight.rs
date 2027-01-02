//! Reuse a separation proof for independent bodies. Scratch only.
//! A command, restore or ordinary solver pass always discards the proof.
use super::*;

// Endpoints sort by position, then velocity. For two adjacent groups
// with distinct positions the last and first entries are the fastest
// possible closing pair. Preserving all these strict gaps also preserves
// every nonadjacent gap by transitivity. Tied endpoints may reorder.
fn separated_ticks(points: &mut [(i32, i32)], mut ticks: i64) -> i64 {
    points.sort_unstable();
    for pair in points.windows(2) {
        let [(left, a), (right, b)] = [pair[0], pair[1]];
        if left != right && a > b {
            // Touching counts as a candidate, so keep one raw unit of gap.
            let gap = i64::from(right) - i64::from(left);
            ticks = ticks.min((gap - 1) / (i64::from(a) - i64::from(b)));
        }
    }
    ticks
}

// Bound either component after an arbitrary fixed-point rotation.
// In quarter_sin, x <= pi/2 (rounded), t < 2.5, so even dropping the
// negative terms gives a multiplier below 1.053. Complementary angles
// sum to at most HALF_PI, hence |sin| + |cos| < 7/4. Allow two raw units
// for the rounded products in rotate. Revisit if the trig kernel changes.
fn rotation_extent(v: Vec2Fx) -> i32 {
    let m = v.x.raw().abs().max(v.y.raw().abs());
    (7 * m + 3) / 4 + 2
}

impl FixedWorld {
    fn spins_apart(&self) -> Option<()> {
        let mut bounds = Vec::with_capacity(self.topology.colliders.len());
        for def in self.topology.colliders.values() {
            let ColliderShape::Convex(shape) = &def.shape else {
                return None;
            };
            let b = self.bodies.get(&def.body)?;
            let pos = relative_vec(&self.config, b.pose.position).ok()?;
            let (lo, hi) = if b.velocity.angular == Fx::ZERO {
                place_shape(shape, pos, b.pose.rotation, def.local_pose).bounds()
            } else {
                let r = rotation_extent(def.local_pose.offset)
                    + match shape {
                        ConvexShape::Box { half_extents } => rotation_extent(*half_extents),
                        ConvexShape::Circle { radius } => radius.raw(),
                        _ => return None,
                    };
                let pad = Vec2Fx::new(Fx(r), Fx(r));
                (pos.sub(pad), pos.add(pad))
            };
            bounds.push((lo.x, hi.x, lo.y, hi.y));
        }
        Self::disjoint(&mut bounds)
    }

    fn disjoint(bounds: &mut [(Fx, Fx, Fx, Fx)]) -> Option<()> {
        bounds.sort_unstable();
        // A crowded column must not turn this speculative check quadratic.
        let mut budget = bounds.len().saturating_mul(32);
        for (i, &(_, right, bottom, top)) in bounds.iter().enumerate() {
            for &(left, _, low, high) in &bounds[i + 1..] {
                if left > right {
                    break;
                }
                budget = budget.checked_sub(1)?;
                if low <= top && bottom <= high {
                    return None;
                }
            }
        }
        Some(())
    }

    // After a command batch, no previous separation proof can be used.
    // Merge aligned owner streams and test simple bounds without allocating
    // convex geometry, pairs or per-body trees. Fall back on any ambiguity.
    pub(super) fn separate_batch(&mut self) -> Option<()> {
        if !self.topology.joints.is_empty()
            || !self.joint_warm.is_empty()
            || !self.contact_warm.is_empty()
            || !self.topology.parked.is_empty()
            || self.bodies.len() != self.topology.colliders.len()
            || self.bodies.len() != self.topology.bodies.len()
            || self.config.limits.max_shape_extent > Fx::from_int(1024)
        {
            return None;
        }
        let dt = Fx::ONE.div(Fx::from_int(self.config.tick_hz as i32));
        let accel = self.config.gravity.scale(dt);
        let mut bounds = Vec::with_capacity(self.bodies.len());
        let mut poses = Vec::with_capacity(self.bodies.len());
        for (((id, b), (owner, def)), col) in self
            .bodies
            .iter()
            .zip(&self.topology.bodies)
            .zip(self.topology.colliders.values())
        {
            if id != owner
                || col.body != *id
                || b.sleeping
                || b.parked
                || !matches!(
                    def.kind,
                    BodyKind::Dynamic {
                        ccd: false,
                        can_sleep: false,
                        ..
                    }
                )
                || col.local_pose != LocalPose::default()
            {
                return None;
            }
            let pad = match &col.shape {
                ColliderShape::Convex(ConvexShape::Box { half_extents })
                    if b.pose.rotation == Angle(0) =>
                {
                    *half_extents
                }
                ColliderShape::Convex(ConvexShape::Aabb { half_extents }) => *half_extents,
                ColliderShape::Convex(ConvexShape::Circle { radius }) => {
                    Vec2Fx::new(*radius, *radius)
                }
                _ => return None,
            };
            let center = relative_vec(&self.config, b.pose.position).ok()?;
            let lo = center.sub(pad);
            let hi = center.add(pad);
            bounds.push((lo.x, hi.x, lo.y, hi.y));
            self.config
                .validate_velocity(b.velocity.linear, b.velocity.angular)
                .ok()?;
            let v = b.velocity.linear.add(accel);
            self.config.validate_velocity(v, b.velocity.angular).ok()?;
            let angle = next_rotation(b.pose.rotation, b.velocity.angular, self.config.tick_hz);
            poses.push(advance(&self.config, b.pose, v.scale(dt), angle).ok()?);
        }
        Self::disjoint(&mut bounds)?;
        for (b, pose) in self.bodies.values_mut().zip(poses) {
            b.velocity.linear = b.velocity.linear.add(accel);
            b.still = 0;
            b.pose = pose;
        }
        Some(())
    }

    pub(super) fn flight_window(&self) -> Option<u32> {
        if self.stats.pairs_tested != 0
            || !self.topology.joints.is_empty()
            || !self.topology.parked.is_empty()
            // Keep rotated offsets and shape vertices well within Q16.16
            // throughout the validated scene (at most 16384 units).
            || self.config.limits.max_shape_extent > Fx::from_int(1024)
            || self.config.origin.chunk.iter().any(|c| c.unsigned_abs() > (i32::MAX as u32 - 32))
        {
            return None;
        }
        let dt = Fx::ONE.div(Fx::from_int(self.config.tick_hz as i32));
        let first = self.bodies.values().next()?.velocity.linear;
        let drift = first.scale(dt);
        let falling = self.config.gravity != Vec2Fx::ZERO;
        let mut spinning = false;
        let mut uniform = true;
        let edge = i64::from(self.config.limits.scene_extent.raw());
        let mut available = i64::from(u32::MAX);
        for (id, b) in &self.bodies {
            let BodyKind::Dynamic {
                ccd: false,
                can_sleep,
                ..
            } = self.topology.body(*id)?.kind
            else {
                return None;
            };
            spinning |= b.velocity.angular != Fx::ZERO;
            if b.sleeping
                || (falling && (can_sleep || b.velocity.linear != first))
                || (can_sleep && b.below_sleep_thresholds(&self.config.sleep))
            {
                return None;
            }
            // Linear motion stays inside the scene iff both endpoints do.
            let [x, y] = self.config.relative_raw(b.pose.position).ok()?;
            let v = b.velocity.linear.scale(dt);
            for (position, speed) in [(x, v.x), (y, v.y)] {
                let step = i64::from(speed.raw());
                if falling {
                    // With common acceleration store a travel budget in
                    // raw units instead of predicting the number of ticks.
                    available = available.min(edge - position.abs());
                } else if step != 0 {
                    let room = edge - position * step.signum();
                    available = available.min(room / step.abs());
                }
            }
            uniform &= v == drift;
        }

        // The just-completed broad phase found no candidate pairs. Equal
        // translations preserve every relative bound, including this tick's
        // position advance. No new sweep is necessary in that case.
        if available == 0 {
            return None;
        }
        if spinning {
            if !uniform {
                return None;
            }
            self.spins_apart()?;
        }
        let mut axes: [Vec<_>; 2] = std::array::from_fn(|_| {
            Vec::with_capacity(if uniform {
                0
            } else {
                2 * self.topology.colliders.len()
            })
        });
        for def in self.topology.colliders.values() {
            let ColliderShape::Convex(shape) = &def.shape else {
                return None;
            };
            if uniform {
                continue;
            }
            let b = self.bodies.get(&def.body)?;
            let pos = relative_vec(&self.config, b.pose.position).ok()?;
            let (lo, hi) = place_shape(shape, pos, b.pose.rotation, def.local_pose).bounds();
            let v = b.velocity.linear.scale(dt);
            axes[0].extend([(lo.x.raw(), v.x.raw()), (hi.x.raw(), v.x.raw())]);
            axes[1].extend([(lo.y.raw(), v.y.raw()), (hi.y.raw(), v.y.raw())]);
        }
        for axis in &mut axes {
            available = separated_ticks(axis, available);
        }
        let cost = if falling { Self::travel(drift) } else { 1 };
        Some((available as u32).saturating_sub(cost))
    }

    // Consume the larger absolute component so the budget bounds
    // cumulative motion on both axes, even across a direction reversal.
    fn travel(delta: Vec2Fx) -> u32 {
        delta
            .x
            .raw()
            .unsigned_abs()
            .max(delta.y.raw().unsigned_abs())
    }

    pub(super) fn fly(&mut self) -> Option<TickResult> {
        // Fall back before mutation for errors so regular error ordering
        // and transactional rollback still apply.
        let tick = self.topology.tick.checked_add(1)?;
        let dt = Fx::ONE.div(Fx::from_int(self.config.tick_hz as i32));
        if self.config.gravity == Vec2Fx::ZERO {
            self.flight -= 1;
            for b in self.bodies.values_mut() {
                if b.velocity.angular != Fx::ZERO {
                    b.pose.rotation =
                        next_rotation(b.pose.rotation, b.velocity.angular, self.config.tick_hz);
                }
                b.pose.position = b.pose.position.offset(b.velocity.linear.scale(dt));
            }
        } else {
            // Equal velocity is stronger than equal rounded displacement.
            // Every body receives the same acceleration before translation.
            let v = self
                .bodies
                .values()
                .next()?
                .velocity
                .linear
                .add(self.config.gravity.scale(dt));
            self.config.validate_velocity(v, Fx::ZERO).ok()?;
            let delta = v.scale(dt);
            self.flight = self.flight.checked_sub(Self::travel(delta))?;
            for b in self.bodies.values_mut() {
                if b.velocity.angular != Fx::ZERO {
                    b.pose.rotation =
                        next_rotation(b.pose.rotation, b.velocity.angular, self.config.tick_hz);
                }
                b.velocity.linear = v;
                b.pose.position = b.pose.position.offset(delta);
            }
        }
        self.queries = QueryBounds::default();
        self.topology.tick = tick;
        Some(TickResult {
            tick,
            ..TickResult::default()
        })
    }
}

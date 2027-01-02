//! Reuse a separation proof for unforced, nonrotating bodies. Scratch only.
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

impl FixedWorld {
    pub(super) fn flight_window(&self) -> Option<u32> {
        if self.config.gravity != Vec2Fx::ZERO
            || self.stats.pairs_tested != 0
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
        let drift = self.bodies.values().next()?.velocity.linear.scale(dt);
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
            if b.sleeping
                || b.velocity.angular != Fx::ZERO
                || (can_sleep && b.below_sleep_thresholds(&self.config.sleep))
            {
                return None;
            }
            // Linear motion stays inside the scene iff both endpoints do.
            let [x, y] = self.config.relative_raw(b.pose.position).ok()?;
            let v = b.velocity.linear.scale(dt);
            for (position, speed) in [(x, v.x), (y, v.y)] {
                let step = i64::from(speed.raw());
                if step != 0 {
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
        Some(available as u32)
    }

    pub(super) fn fly(&mut self) -> Result<TickResult, PhysicsError> {
        // Positions, constant velocities and unchanged checkpoint size were
        // validated before caching. Tick overflow is the only remaining error.
        let tick = self
            .topology
            .tick
            .checked_add(1)
            .ok_or(PhysicsError::LimitExceeded("tick"))?;
        let dt = Fx::ONE.div(Fx::from_int(self.config.tick_hz as i32));
        for b in self.bodies.values_mut() {
            b.pose.position = b.pose.position.offset(b.velocity.linear.scale(dt));
        }
        self.queries = QueryBounds::default();
        self.topology.tick = tick;
        self.flight -= 1;
        Ok(TickResult {
            tick,
            ..TickResult::default()
        })
    }
}

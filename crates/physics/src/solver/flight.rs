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

    // Rotation samples use the current body's original center and only
    // static targets. Earlier movers may already have advanced, but their
    // bounds can only make this all-pairs proof more restrictive.
    pub(super) fn clear_rotations(&self) -> Option<()> {
        let mut bounds = Vec::with_capacity(self.topology.colliders.len());
        for def in self.topology.colliders.values() {
            let ColliderShape::Convex(ConvexShape::Box { half_extents }) = &def.shape else {
                return None;
            };
            let body = self.bodies.get(&def.body)?;
            let center = relative_vec(&self.config, body.pose.position).ok()?;
            if def.local_pose != LocalPose::default()
                || Self::travel(center) > Fx::from_int(4096).raw() as u32
                || Self::travel(*half_extents) > Fx::from_int(1024).raw() as u32
            {
                return None;
            }
            let radius = Fx(rotation_extent(*half_extents));
            bounds.push((
                center.x.sub(radius),
                center.x.add(radius),
                center.y.sub(radius),
                center.y.add(radius),
            ));
        }
        Self::disjoint(&mut bounds)
    }

    // Called once, before the first translating sweep. Restrict the
    // proof to simple non-turning shapes in a small coordinate envelope.
    // Any unresolved case goes through the ordinary casts.
    pub(super) fn clear_translations(&self, deltas: &[(BodyId, Vec2Fx, bool)]) -> Option<()> {
        if deltas.len() < 8
            || !deltas.iter().take(8).all(|d| d.2)
            || self.bodies.len() != self.topology.colliders.len()
        {
            return None;
        }
        // Static and sleeping bodies need no motion allowance beyond
        // the common margin. Still include their shapes in the sweep.
        // A kinematic shove could move an earlier body farther than M.
        if deltas.len() != self.bodies.len()
            && self
                .topology
                .bodies
                .values()
                .any(|b| matches!(b.kind, BodyKind::Kinematic))
        {
            return None;
        }
        let motion = deltas.iter().map(|d| Self::travel(d.1)).max()?;
        if motion > Fx::from_int(1024).raw() as u32 {
            return None;
        }
        // For max component M, an earlier target can already have advanced
        // M, and a relative cast travels at most 2M per axis. Expanding both
        // sides by 4M leaves a strict gap larger than the relative speed
        // (at most 2 sqrt(2) M), even at the endpoint. Thus the conservative
        // cast reaches its endpoint without consuming its iteration budget.
        let margin = Fx(4 * motion as i32);
        let mut bounds = Vec::with_capacity(self.bodies.len());
        for ((id, b), col) in self.bodies.iter().zip(self.topology.colliders.values()) {
            if col.body != *id
                || b.velocity.angular != Fx::ZERO
                || col.local_pose != LocalPose::default()
            {
                return None;
            }
            let half = match &col.shape {
                ColliderShape::Convex(ConvexShape::Box { half_extents })
                    if b.pose.rotation == Angle(0) =>
                {
                    *half_extents
                }
                ColliderShape::Convex(ConvexShape::Aabb { half_extents }) => *half_extents,
                _ => return None,
            };
            let center = relative_vec(&self.config, b.pose.position).ok()?;
            // Even the farthest pair of translated corners must fit the
            // cast kernel's signed Q16.16 distance and coordinate ranges.
            if Self::travel(center) > Fx::from_int(4096).raw() as u32
                || Self::travel(half) > Fx::from_int(1024).raw() as u32
            {
                return None;
            }
            let pad = half.add(Vec2Fx::new(margin, margin));
            let lo = center.sub(pad);
            let hi = center.add(pad);
            bounds.push((lo.x, hi.x, lo.y, hi.y));
        }
        Self::disjoint(&mut bounds)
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

#[test]
fn free_motion_matches_full_steps() {
    fn velocity(x: i32) -> Velocity {
        Velocity {
            linear: Vec2Fx::new(Fx::from_int(x), Fx::ZERO),
            angular: Fx::ZERO,
        }
    }
    for (x, speed) in [(1023, 2), (1023, 1), (1023, -2), (16367, 2)] {
        let mut w = FixedWorld::new(
            FixedFactory::default().id().clone(),
            PhysicsConfig {
                gravity: Vec2Fx::ZERO,
                ..Default::default()
            },
        );
        let mut cmds = Vec::new();
        for (id, dx, v) in [(1, 0, 2), (2, 10, speed)] {
            let body = BodyId(id);
            cmds.push(PhysicsCommand::InsertBody(
                body,
                BodyDef {
                    kind: BodyKind::Dynamic {
                        mass: Fx::ONE,
                        inertia: Fx::ONE,
                        can_sleep: false,
                        ccd: false,
                    },
                    pose: Pose {
                        position: WorldPos::from_units(Fx::from_int(x + dx), Fx::ZERO),
                        rotation: Angle(0),
                    },
                    velocity: velocity(v),
                },
            ));
            cmds.push(PhysicsCommand::InsertCollider(
                ColliderId(id),
                ColliderDef {
                    body,
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::Convex(ConvexShape::Box {
                        half_extents: Vec2Fx::new(Fx::ONE, Fx::ONE),
                    }),
                    kind: ColliderKind::Solid,
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                },
            ));
        }
        w.step(&cmds).unwrap();
        w.step(&[]).unwrap();
        assert!(w.flight > 0);
        let mut reference = w.clone();
        let mut failed = false;
        let mut contact = false;
        for i in 0..260 {
            let command = [PhysicsCommand::SetVelocity(BodyId(2), velocity(-2))];
            let changes: &[_] = if i == 85 && speed == 2 && x == 1023 {
                &command
            } else {
                &[]
            };
            reference.flight = 0;
            let before = w.snapshot();
            let result = w.step(changes);
            assert_eq!(result, reference.step(changes));
            assert_eq!(w.snapshot(), reference.snapshot());
            if let Ok(events) = result {
                contact |= events.solver.pairs_tested > 0;
            } else {
                failed = true;
                assert_eq!(w.snapshot(), before);
                break;
            }
            if i == 30 {
                w.restore(&w.snapshot()).unwrap();
                assert_eq!(w.flight, 0);
            }
            let filter = QueryFilter {
                collision: CollisionFilter::ALL,
                exclude_body: None,
                include_sensors: false,
                include_one_way: false,
            };
            let ray = |world: &FixedWorld| {
                world.raycast(
                    WorldPos::from_units(Fx::from_int(x - 3), Fx::ZERO),
                    Vec2Fx::new(Fx::from_int(20), Fx::ZERO),
                    filter,
                )
            };
            assert_eq!(ray(&w), ray(&reference));
        }
        assert_eq!(failed, x == 16367);
        if speed == -2 || (x == 1023 && speed == 2) {
            assert!(contact);
        }
    }
}

#[test]
fn crossing_bound_matches_all_strict_pairs() {
    for shift in -8..=8 {
        let mut points = [(5, -1), (5, shift), (-3, 1), (-3, 4), (18, -2), (18, shift)];
        let expected = (1..=60)
            .find(|&t| {
                points
                    .iter()
                    .any(|&(x, a)| points.iter().any(|&(y, b)| x < y && x + t * a >= y + t * b))
            })
            .unwrap_or(61)
            - 1;
        assert_eq!(separated_ticks(&mut points, 60), i64::from(expected));
    }
    assert_eq!(separated_ticks(&mut [(0, 1), (8, -1)], 12), 3);
    assert_eq!(separated_ticks(&mut [(0, -1), (8, 1)], 12), 12);
    assert_eq!(
        separated_ticks(&mut [(i32::MIN, i32::MAX), (i32::MAX, i32::MIN)], 12),
        0
    );
}

#[test]
fn gravity_steps_match_full_solver_until_limits_or_changes() {
    let mut w = FixedWorld::new(
        FixedFactory::default().id().clone(),
        PhysicsConfig::default(),
    );
    let commands = [1, 2].map(|i| {
        PhysicsCommand::InsertBody(
            BodyId(i),
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: false,
                },
                pose: Pose {
                    position: WorldPos::from_units(Fx::from_int(i as i32 * 4), Fx::ZERO),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        )
    });
    w.step(&commands).unwrap();
    w.step(&[]).unwrap();
    assert!(w.flight > 0);
    let mut full = w.clone();
    for i in 0..180 {
        full.flight = 0;
        let change = [PhysicsCommand::SetVelocity(
            BodyId(1),
            Velocity {
                linear: Vec2Fx::new(Fx::ONE, Fx::ZERO),
                angular: Fx::ZERO,
            },
        )];
        let commands: &[_] = if i == 145 { &change } else { &[] };
        assert_eq!(w.step(commands), full.step(commands));
        assert_eq!(w.snapshot(), full.snapshot());
        if i >= 145 {
            assert_eq!(w.flight, 0);
        }
    }

    let mut capped = FixedWorld::new(
        FixedFactory::default().id().clone(),
        PhysicsConfig::default(),
    );
    capped.config.limits.max_motion = Fx::ONE;
    capped.step(&commands).unwrap();
    let mut reference = capped.clone();
    for _ in 0..400 {
        let before = capped.snapshot();
        reference.flight = 0;
        let result = capped.step(&[]);
        assert_eq!(result, reference.step(&[]));
        assert_eq!(capped.snapshot(), reference.snapshot());
        if result.is_err() {
            assert_eq!(capped.snapshot(), before);
            return;
        }
    }
    panic!("expected velocity limit");
}

#[test]
fn spinning_boxes_need_clearance_for_every_angle() {
    for distance in [Fx::from_int(4), Fx::ratio(5, 2)] {
        let mut w = FixedWorld::new(
            FixedFactory::default().id().clone(),
            PhysicsConfig {
                gravity: Vec2Fx::ZERO,
                ..Default::default()
            },
        );
        let mut commands = Vec::new();
        for i in 1..=2 {
            let body = BodyId(i);
            commands.push(PhysicsCommand::InsertBody(
                body,
                BodyDef {
                    kind: BodyKind::Dynamic {
                        mass: Fx::ONE,
                        inertia: Fx::ONE,
                        can_sleep: false,
                        ccd: false,
                    },
                    pose: Pose {
                        position: WorldPos::from_units(
                            if i == 1 { Fx::ZERO } else { distance },
                            Fx::ZERO,
                        ),
                        rotation: Angle(0),
                    },
                    velocity: Velocity {
                        linear: Vec2Fx::ZERO,
                        angular: Fx::ratio(if i == 1 { 1 } else { -1 }, 2),
                    },
                },
            ));
            commands.push(PhysicsCommand::InsertCollider(
                ColliderId(i),
                ColliderDef {
                    body,
                    shape: ColliderShape::Convex(ConvexShape::Box {
                        half_extents: Vec2Fx::new(Fx::ONE, Fx::ONE),
                    }),
                    local_pose: LocalPose::default(),
                    filter: CollisionFilter::ALL,
                    kind: ColliderKind::Solid,
                    material: Material::default(),
                },
            ));
        }
        w.step(&commands).unwrap();
        w.step(&[]).unwrap();
        assert_eq!(w.flight > 0, distance == Fx::from_int(4));
        let mut reference = w.clone();
        let mut tested = false;
        for _ in 0..300 {
            reference.flight = 0;
            let event = w.step(&[]).unwrap();
            tested |= event.solver.pairs_tested > 0;
            assert_eq!(event, reference.step(&[]).unwrap());
            assert_eq!(w.snapshot(), reference.snapshot());
        }
        assert_eq!(tested, distance < Fx::from_int(4));
    }
}

#[test]
fn edits_recheck_bounds_and_fall_back_on_contact() {
    let mut w = FixedWorld::new(
        FixedFactory::default().id().clone(),
        PhysicsConfig {
            gravity: Vec2Fx::ZERO,
            ..Default::default()
        },
    );
    let mut cmds = Vec::new();
    for (i, x) in [(1, 0), (2, 3)] {
        let body = BodyId(i);
        cmds.push(PhysicsCommand::InsertBody(
            body,
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: false,
                },
                pose: Pose {
                    position: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
                    rotation: Angle(0),
                },
                velocity: Velocity {
                    linear: Vec2Fx::new(if i == 1 { Fx::ONE } else { -Fx::ONE }, Fx::ZERO),
                    angular: Fx::ZERO,
                },
            },
        ));
        cmds.push(PhysicsCommand::InsertCollider(
            ColliderId(i),
            ColliderDef {
                body,
                shape: ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
                local_pose: LocalPose::default(),
                filter: CollisionFilter::ALL,
                kind: ColliderKind::Solid,
                material: Material::default(),
            },
        ));
    }
    w.step(&cmds).unwrap();
    assert!(w.clone().separate_batch().is_some());
    let mut full = w.clone();
    let mut contact = false;
    for _ in 0..60 {
        full.flight = 0;
        full.equilibrium = false;
        let v = w.body(BodyId(1)).unwrap().velocity;
        let event = w
            .step(&[PhysicsCommand::SetVelocity(BodyId(1), v)])
            .unwrap();
        assert_eq!(event, full.step(&[]).unwrap());
        assert_eq!(w.snapshot(), full.snapshot());
        contact |= event.solver.pairs_tested > 0;
    }
    assert!(contact);
}

#[test]
fn ccd_clearance_requires_strict_padding_and_no_turns() {
    let mut world = FixedWorld::new(
        FixedFactory::default().id().clone(),
        PhysicsConfig {
            gravity: Vec2Fx::ZERO,
            ..Default::default()
        },
    );
    let mut commands = Vec::new();
    for i in 1..=8 {
        let body = BodyId(i);
        commands.push(PhysicsCommand::InsertBody(
            body,
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: true,
                    can_sleep: false,
                },
                pose: Pose {
                    position: WorldPos::from_units(Fx::from_int(i as i32 * 4), Fx::ZERO),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        ));
        commands.push(PhysicsCommand::InsertCollider(
            ColliderId(i),
            ColliderDef {
                body,
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx::ONE, Fx::ONE),
                }),
                local_pose: LocalPose::default(),
                filter: CollisionFilter::ALL,
                kind: ColliderKind::Solid,
                material: Material::default(),
            },
        ));
    }
    world.step(&commands).unwrap();
    let mut deltas: Vec<_> = (1..=8).map(|id| (BodyId(id), Vec2Fx::ZERO, true)).collect();
    deltas[0].1.x = Fx::ratio(1, 4);
    assert!(world.clear_translations(&deltas).is_none());
    deltas[0].1.x = Fx(deltas[0].1.x.raw() - 1);
    assert!(world.clear_translations(&deltas).is_some());
    for &(id, delta, _) in &deltas {
        assert!(
            world
                .first_convex_hit(id, delta, &deltas, &BTreeSet::new())
                .unwrap()
                .is_none()
        );
    }
    world.bodies.get_mut(&BodyId(8)).unwrap().velocity.angular = Fx::ONE;
    assert!(world.clear_translations(&deltas).is_none());
}

#[test]
fn rotating_ccd_requires_strict_separation_from_static_boxes() {
    let mut world = FixedWorld::new(
        FixedFactory::default().id().clone(),
        PhysicsConfig::default(),
    );
    let half_extents = Vec2Fx::new(Fx::ONE, Fx::ONE);
    let gap = rotation_extent(half_extents) * 2;
    for i in 1..=2 {
        let body = BodyId(i);
        let kind = if i == 1 {
            BodyKind::Static
        } else {
            BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                ccd: true,
                can_sleep: false,
            }
        };
        world
            .step(&[
                PhysicsCommand::InsertBody(
                    body,
                    BodyDef {
                        kind,
                        pose: Pose {
                            position: WorldPos::from_units(Fx::from_int(i as i32 * 4), Fx::ZERO),
                            rotation: Angle(0),
                        },
                        velocity: Velocity::default(),
                    },
                ),
                PhysicsCommand::InsertCollider(
                    ColliderId(i),
                    ColliderDef {
                        body,
                        shape: ColliderShape::Convex(ConvexShape::Box { half_extents }),
                        local_pose: LocalPose::default(),
                        filter: CollisionFilter::ALL,
                        kind: ColliderKind::Solid,
                        material: Material::default(),
                    },
                ),
            ])
            .unwrap();
    }
    let origin = world.bodies[&BodyId(1)].pose.position;
    for extra in [0, 1] {
        world.bodies.get_mut(&BodyId(2)).unwrap().pose.position =
            origin.offset(Vec2Fx::new(Fx(gap + extra), Fx::ZERO));
        assert_eq!(world.clear_rotations().is_some(), extra == 1);
    }
    world
        .topology
        .colliders
        .get_mut(&ColliderId(2))
        .unwrap()
        .local_pose
        .offset
        .x = Fx::ONE;
    assert!(world.clear_rotations().is_none());
}

#[test]
fn translation_clearance_includes_the_stationary_obstacle() {
    let mut w = FixedWorld::new(
        FixedFactory::default().id().clone(),
        PhysicsConfig {
            gravity: Vec2Fx::ZERO,
            ..Default::default()
        },
    );
    let mut commands = Vec::new();
    for i in 1..=9 {
        let id = BodyId(i);
        let kind = if i == 9 {
            BodyKind::Static
        } else {
            BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                ccd: true,
                can_sleep: false,
            }
        };
        commands.push(PhysicsCommand::InsertBody(
            id,
            BodyDef {
                kind,
                pose: Pose {
                    position: WorldPos::from_units(Fx::from_int(i as i32 * 4), Fx::ZERO),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        ));
        commands.push(PhysicsCommand::InsertCollider(
            ColliderId(i),
            ColliderDef {
                body: id,
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx::ONE, Fx::ONE),
                }),
                local_pose: LocalPose::default(),
                filter: CollisionFilter::ALL,
                kind: ColliderKind::Solid,
                material: Material::default(),
            },
        ));
    }
    w.step(&commands).unwrap();
    let deltas: Vec<_> = (1..=8)
        .map(|i| (BodyId(i), Vec2Fx::new(Fx::ratio(1, 8), Fx::ZERO), true))
        .collect();
    assert!(w.clear_translations(&deltas).is_some());
    let obstacle = BodyId(9);
    w.topology.bodies.get_mut(&obstacle).unwrap().kind = BodyKind::Kinematic;
    assert!(w.clear_translations(&deltas).is_none());
    w.topology.bodies.get_mut(&obstacle).unwrap().kind = BodyKind::Static;
    // Touching expanded bounds must fall back to ordinary casts.
    w.bodies.get_mut(&obstacle).unwrap().pose.position =
        WorldPos::from_units(Fx::from_int(35), Fx::ZERO);
    assert!(w.clear_translations(&deltas).is_none());
}

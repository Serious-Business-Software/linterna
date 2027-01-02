//! Independent movers on fixed supports. Rebuild candidates every tick and
//! stage results until every old pair and every new bound has been checked.
use super::*;

struct Proxy<'a> {
    id: ColliderId,
    def: &'a BodyDef,
    body: FixedBody,
    shape: Convex,
    material: Material,
    support: Option<usize>,
}

// Require one candidate per mover, with the moving collider first. Static
// supports may be shared. Any extra candidate sends the tick to the graph.
fn match_supports(rows: &mut [Proxy<'_>]) -> Option<()> {
    let mut bounds: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let (lo, hi) = r.shape.bounds();
            (lo.x, hi.x, lo.y, hi.y, i)
        })
        .collect();
    bounds.sort_unstable_by_key(|v| v.0);
    let mut budget = rows.len().saturating_mul(64);
    for (n, &(_, right, bottom, top, i)) in bounds.iter().enumerate() {
        for &(left, _, low, high, j) in &bounds[n + 1..] {
            if left > right {
                break;
            }
            budget = budget.checked_sub(1)?;
            if low > top || bottom > high {
                continue;
            }
            let (a, b) = (i.min(j), i.max(j));
            if !matches!(rows[a].def.kind, BodyKind::Dynamic { .. })
                || rows[b].def.kind != BodyKind::Static
                || rows[a].support.replace(b).is_some()
            {
                return None;
            }
        }
    }
    Some(())
}

const MOVER: BodyId = BodyId(1);
const SUPPORT: BodyId = BodyId(2);

impl FixedWorld {
    // Reuse the exact row solver in a two-body scratch world. Neither
    // shock (only applies to dynamic b) nor sleeping is eligible here.
    fn solve_support(&mut self, m: &mut Manifold) -> Option<()> {
        let list = std::slice::from_mut(m);
        let rows = list[0].points.len() as u32 * 2;
        self.stats.awake_rows += rows;
        self.stats.pairs_tested += 1;
        self.warm_start_contacts(list, &[0]).ok()?;
        let passes = self.config.solver.iterations.max(1);
        for pass in 0..passes {
            if !self.solve_manifold(list, 0).ok()? {
                self.stats.solved_rows = self
                    .stats
                    .solved_rows
                    .saturating_add(rows.saturating_mul(passes - pass - 1));
                break;
            }
        }
        self.position_correct(list, &[0]).ok()
    }

    pub(super) fn support_step(&mut self) -> Option<TickResult> {
        let tick = self.topology.tick.checked_add(1)?;
        if !self.topology.joints.is_empty()
            || !self.joint_warm.is_empty()
            || !self.topology.parked.is_empty()
            || self.bodies.len() != self.topology.bodies.len()
            || self.bodies.len() != self.topology.colliders.len()
        {
            return None;
        }
        // Reject common stacked or coupled worlds before placing any shapes.
        let first = self.contact_warm.keys().next()?;
        if !self.is_dynamic(self.topology.collider(first.first)?.body)
            || self
                .topology
                .body(self.topology.collider(first.second)?.body)?
                .kind
                != BodyKind::Static
        {
            return None;
        }
        let mut rows = Vec::with_capacity(self.bodies.len());
        for (((id, body), (owner, def)), (&cid, col)) in self
            .bodies
            .iter()
            .zip(&self.topology.bodies)
            .zip(&self.topology.colliders)
        {
            if id != owner
                || *id != col.body
                || body.parked
                || body.sleeping
                || col.kind != ColliderKind::Solid
                || col.filter != CollisionFilter::ALL
                || col.material.restitution != Fx::ZERO
            {
                return None;
            }
            match def.kind {
                BodyKind::Dynamic {
                    ccd: false,
                    can_sleep: false,
                    ..
                } => self
                    .config
                    .validate_velocity(body.velocity.linear, body.velocity.angular)
                    .ok()?,
                BodyKind::Static => {}
                _ => return None,
            }
            let ColliderShape::Convex(shape) = &col.shape else {
                return None;
            };
            let center = relative_vec(&self.config, body.pose.position).ok()?;
            rows.push(Proxy {
                id: cid,
                def,
                body: *body,
                shape: place_shape(shape, center, body.pose.rotation, col.local_pose),
                material: col.material,
                support: None,
            });
        }
        match_supports(&mut rows)?;
        let mut scratch = Self::new(self.id.clone(), self.config.clone());
        let dt = Fx::ONE.div(Fx::from_int(self.config.tick_hz as i32));
        let gravity = self.config.gravity.scale(dt);
        let mut prior = self.contact_warm.iter().peekable();
        let mut warm = Vec::with_capacity(self.contact_warm.len());
        for i in 0..rows.len() {
            let a = &rows[i];
            if a.def.kind == BodyKind::Static {
                continue;
            }
            let b = &rows[a.support?];
            let contact = contact_manifold(&a.shape, &b.shape)?;
            let mut body = a.body;
            body.velocity.linear = body.velocity.linear.add(gravity);
            scratch.topology.bodies.insert(MOVER, *a.def);
            scratch.topology.bodies.insert(SUPPORT, *b.def);
            scratch.bodies.insert(MOVER, body);
            scratch.bodies.insert(SUPPORT, b.body);
            let face = scratch
                .reduce_face(MOVER, SUPPORT, contact.normal, contact.points)
                .ok()?;
            let mut impulses = [ContactImpulse::default(); 2];
            let mut count = 0;
            while let Some((k, v)) = prior.peek() {
                if k.first != a.id || k.second != b.id {
                    break;
                }
                if count >= 2 || k.feature != ContactFeature::Point(count as u32) {
                    return None;
                }
                impulses[count] = **v;
                count += 1;
                prior.next();
            }
            // Begin/end edges require the full event path. A newly exposed
            // point resets both impulses just like keep_contact_warm.
            if count == 0 || face.is_empty() || face.len() > 2 {
                return None;
            }
            if count < face.len() {
                impulses = [ContactImpulse::default(); 2];
            }
            let mut m = Manifold {
                a: MOVER,
                b: SUPPORT,
                normal: contact.normal,
                friction: a.material.mix(b.material).friction,
                restitution: Fx::ZERO,
                points: face
                    .into_iter()
                    .enumerate()
                    .map(|(slot, p)| ManifoldPoint {
                        key: ContactKey {
                            first: a.id,
                            second: b.id,
                            feature: ContactFeature::Point(slot as u32),
                        },
                        normal_impulse: impulses[slot].normal,
                        tangent_impulse: impulses[slot].tangent,
                        point: p.point,
                        depth: p.depth,
                        bias: Fx::ZERO,
                    })
                    .collect(),
            };
            scratch.solve_support(&mut m)?;
            let mut solved = scratch.bodies[&MOVER];
            solved.still = 0;
            self.config
                .validate_velocity(solved.velocity.linear, solved.velocity.angular)
                .ok()?;
            solved.pose = advance(
                &self.config,
                solved.pose,
                solved.velocity.linear.scale(dt),
                next_rotation(
                    solved.pose.rotation,
                    solved.velocity.angular,
                    self.config.tick_hz,
                ),
            )
            .ok()?;
            rows[i].body = solved;
            warm.extend(m.points.into_iter().map(|p| {
                (
                    p.key,
                    ContactImpulse {
                        normal: p.normal_impulse,
                        tangent: p.tangent_impulse,
                    },
                )
            }));
        }
        if prior.next().is_some() {
            return None;
        }
        // Only point features, so each added warm row costs exactly 29 bytes.
        if warm.len() > self.contact_warm.len()
            && self.state_len() + 29 * (warm.len() - self.contact_warm.len())
                > self.config.limits.max_checkpoint_bytes as usize
        {
            return None;
        }
        self.equilibrium = self.bodies.values().eq(rows.iter().map(|r| &r.body))
            && self
                .contact_warm
                .iter()
                .eq(warm.iter().map(|(k, v)| (k, v)));
        self.contact_warm = warm.into_iter().collect();
        for (b, row) in self.bodies.values_mut().zip(rows) {
            *b = row.body;
        }
        self.queries = QueryBounds::default();
        self.touched.clear();
        self.flight = 0;
        self.stats = scratch.stats;
        self.topology.tick = tick;
        Some(TickResult {
            tick,
            solver: self.stats,
            ..TickResult::default()
        })
    }
}

mod tests {
    use super::*;

    #[allow(
        dead_code,
        reason = "shared fixture for the two private solver tests below"
    )]
    fn scene(id: BackendId, friction: Fx) -> FixedWorld {
        let mut w = FixedWorld::new(
            id,
            PhysicsConfig {
                gravity: Vec2Fx::new(Fx::ZERO, Fx::from_int(10)),
                ..Default::default()
            },
        );
        let mut commands = Vec::new();
        for n in 1..=3 {
            let floor = n == 3;
            let body = BodyId(n + 10);
            let pos = if floor {
                (Fx::ZERO, Fx::ratio(199, 100))
            } else {
                (Fx::from_int(n as i32 * 5 - 8), Fx::ZERO)
            };
            commands.push(PhysicsCommand::InsertBody(
                body,
                BodyDef {
                    kind: if floor {
                        BodyKind::Static
                    } else {
                        BodyKind::Dynamic {
                            mass: Fx::ONE,
                            inertia: Fx::ONE,
                            ccd: false,
                            can_sleep: false,
                        }
                    },
                    pose: Pose {
                        position: WorldPos::from_units(pos.0, pos.1),
                        rotation: Angle(0),
                    },
                    velocity: Velocity {
                        linear: if floor {
                            Vec2Fx::ZERO
                        } else {
                            Vec2Fx::new(Fx::ratio(1, 4), Fx::ZERO)
                        },
                        angular: Fx::ZERO,
                    },
                },
            ));
            commands.push(PhysicsCommand::InsertCollider(
                ColliderId(n),
                ColliderDef {
                    body,
                    local_pose: LocalPose::default(),
                    kind: ColliderKind::Solid,
                    filter: CollisionFilter::ALL,
                    material: Material {
                        friction,
                        restitution: Fx::ZERO,
                    },
                    shape: ColliderShape::Convex(ConvexShape::Box {
                        half_extents: Vec2Fx::new(
                            if floor { Fx::from_int(8) } else { Fx::ONE },
                            Fx::ONE,
                        ),
                    }),
                },
            ));
        }
        w.step(&commands).unwrap();
        w
    }

    #[test]
    fn shared_support_matches_graph() {
        for id in [fixed_backend_id(), fixed_backend_id_latest()] {
            for friction in [Fx::ZERO, Fx::ratio(1, 3)] {
                let mut w = scene(id.clone(), friction);
                let mut graph = w.clone();
                for tick in 0..200 {
                    // Friction can tip a box off the face. Validate both
                    // the fast solve and every transition back to the graph.
                    let step = w.support_step();
                    if tick == 0 {
                        assert!(step.is_some());
                    }
                    assert_eq!(
                        step.unwrap_or_else(|| w.step(&[]).unwrap()),
                        graph.step_general(&[]).unwrap()
                    );
                    assert_eq!(w.snapshot(), graph.snapshot());
                }
            }
        }
    }

    #[test]
    fn extra_pair_or_departure_falls_back_before_commit() {
        for x in [-3, 12] {
            let mut w = scene(fixed_backend_id(), Fx::ZERO);
            w.bodies.get_mut(&BodyId(12)).unwrap().pose.position =
                WorldPos::from_units(Fx::from_int(x), Fx::ZERO);
            let mut graph = w.clone();
            assert!(w.support_step().is_none());
            assert_eq!(w.snapshot(), graph.snapshot());
            let step = w.step(&[]).unwrap();
            assert!(!step.contacts.is_empty());
            assert_eq!(step, graph.step_general(&[]).unwrap());
            assert_eq!(w.snapshot(), graph.snapshot());
        }
    }
}

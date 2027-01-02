//! Four ray wheels on one dynamic chassis. Local forward is -Z.
//! All forces are per unit chassis mass, with equal static weight shares.
use crate::Pose3;
use crate::{Body3dId, CollisionFilter, Physics3dBackend, Velocity3};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};

#[derive(Clone, Copy, Debug)]
pub struct Vehicle3d {
    /// Left front, right front, left rear, right rear, in chassis space.
    pub mounts: [Vec3Fx; 4],
    pub radius: Fx,
    /// Distance from mount to wheel centre at full extension.
    pub travel: Fx,
    /// Spring acceleration per metre and damping per metre/second.
    pub spring: Fx,
    pub damping: Fx,
    /// Inertia divided by mass in square metres.
    pub inertia: Fx,
    /// Peak tyre force divided by normal force.
    pub grip: Fx,
    /// Full throttle acceleration in metres per second squared.
    pub engine: Fx,
    pub braking: Fx,
    /// Must select road surfaces and exclude the chassis.
    pub road: CollisionFilter,
}
impl Default for Vehicle3d {
    fn default() -> Self {
        let x = Fx::ratio(4, 5);
        let z = Fx::ratio(5, 4);
        Self {
            mounts: [(-x, -z), (x, -z), (-x, z), (x, z)].map(|(x, z)| Vec3Fx::new(x, Fx::ZERO, z)),
            radius: Fx::ratio(7, 20),
            travel: Fx::ratio(9, 20),
            spring: Fx::from_int(100),
            damping: Fx::from_int(18),
            inertia: Fx::ratio(3, 2),
            grip: Fx::ratio(11, 10),
            engine: Fx::from_int(8),
            braking: Fx::from_int(12),
            road: CollisionFilter {
                layers: u32::MAX,
                mask: 1,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel3d {
    pub ground: Option<Body3dId>,
    pub normal: Vec3Fx,
    pub extension: Fx,
    /// Normal impulse divided by chassis mass, in metres per second.
    pub load: Fx,
}

fn below(v: Vec3Fx, limit: Fx) -> bool {
    v.length_sq_raw() < (limit.raw() as u128).pow(2)
}

fn bounded(v: Vec3Fx, max: Fx) -> Vec3Fx {
    // Compare against the next raw unit to preserve floor(sqrt(n)) > max.
    if v.length_sq_raw() >= (max.raw() as u128 + 1).pow(2) {
        v.normalize_or_zero().scale_sat(max)
    } else {
        v
    }
}

impl Vehicle3d {
    /// Apply suspension only before the world step. Returns None for a missing body.
    pub fn suspend(&self, w: &mut impl Physics3dBackend, id: Body3dId) -> Option<[Wheel3d; 4]> {
        self.update(w, id, None, Driver3d::default())
    }

    /// Apply suspension and tyre impulses once before stepping the world.
    pub fn drive(
        &self,
        w: &mut impl Physics3dBackend,
        id: Body3dId,
        state: &mut Vehicle3dState,
        input: Driver3d,
    ) -> Option<[Wheel3d; 4]> {
        self.update(w, id, Some(state), input)
    }

    fn update(
        &self,
        w: &mut impl Physics3dBackend,
        id: Body3dId,
        mut state: Option<&mut Vehicle3dState>,
        input: Driver3d,
    ) -> Option<[Wheel3d; 4]> {
        let body = w.body_state(id)?;
        let pose = body.pose;
        let up = pose.rotation.rotate(Vec3Fx::Y);
        let dt = Fx::ONE.div_sat(Fx::from_int(w.config().tick_hz as i32));
        let gravity = w.config().gravity.scale_sat(dt);
        let mut velocity = body.velocity;
        velocity.linear = bounded(velocity.linear, Fx::from_int(90));
        // Leave enough stroke for a landing even after a long free fall.
        let fall = Fx::from_int(16).min(self.travel.div_sat(dt).mul_sat(Fx::ratio(2, 3)));

        velocity.angular = bounded(velocity.angular, Fx::from_int(8));
        let mut delta = Velocity3::default();
        let reach = self.travel.add_sat(self.radius);
        let arms = self.mounts.map(|mount| pose.rotation.rotate(mount));
        let origins = arms.map(|arm| pose.position.offset(arm));
        let contacts = w
            .raycast_parallel(origins, -up, reach, self.road)
            .map(|hit| hit.filter(|h| h.body != id && h.normal.dot(up) >= Fx::ratio(1, 2)));
        // Match the road plane even at a join between sections. In flight
        // keep the free-fall limit so the next ray cannot skip the ground.
        let normal = contacts
            .iter()
            .flatten()
            .map(|hit| hit.normal)
            .reduce(Vec3Fx::add_sat)
            .map_or(Vec3Fx::Y, Vec3Fx::normalize_or_zero);
        let closing = -velocity.linear.dot(normal);
        if closing > fall {
            velocity.linear = velocity.linear.add_sat(normal.scale_sat(closing - fall));
        }
        let inertia = self.inertia.max(Fx::ratio(1, 4));
        let quiet = Fx::ratio(1, 200);
        let mut headings = [None; 2];
        let wheels = std::array::from_fn(|i| {
            let arm = arms[i];
            let hit = contacts[i];
            let mut wheel = Wheel3d {
                extension: self.travel,
                ..Wheel3d::default()
            };
            let Some(hit) = hit else {
                return wheel;
            };
            let rotational = velocity.angular.cross(arm);
            let point_speed = velocity.linear.add_sat(rotational);
            // All four wheels react to the same pre-step spin. Each has a
            // quarter share of the correction. Its angular gain is at most
            // |arm| squared / inertia, so scale only the feedback term.
            let radius_sq = Fx((arm.length_sq_raw() >> 16).min(i32::MAX as u128) as i32);
            let gain = inertia.div_sat(radius_sq.max(inertia));
            let feedback = velocity.linear.add_sat(rotational.scale_sat(gain));
            // The damper already applies only damping * dt of the error.
            // Leave its response intact when that fraction is small enough.
            let damping_step = self.damping.mul_sat(dt);
            let speed = if damping_step <= gain {
                point_speed.dot(hit.normal)
            } else {
                let scale = gain.div_sat(damping_step);
                velocity
                    .linear
                    .add_sat(rotational.scale_sat(scale))
                    .dot(hit.normal)
            };
            let compression = reach - hit.distance;
            let spring = self.spring.mul_sat(compression);
            let impulse = spring.sub_sat(self.damping.mul_sat(speed)).mul_sat(dt);
            // A unilateral bump stop removes inward speed near the end of travel.
            let extension = (self.travel - compression).max(Fx::ZERO);
            let stop =
                (-feedback.dot(hit.normal)).sub_sat(extension.mul_sat(Fx::ratio(1, 2)).div_sat(dt));
            let load = impulse
                .max(stop)
                .clamp(Fx::ZERO, Fx::from_int(24))
                .mul_sat(Fx::ratio(1, 4));
            wheel = Wheel3d {
                ground: Some(hit.body),
                normal: hit.normal,
                extension,
                load,
            };
            let mut push = hit.normal.scale_sat(load);
            if let Some(s) = state.as_mut() {
                let heading = *headings[i / 2].get_or_insert_with(|| {
                    pose.rotation
                        .mul(steering(i, input.steer))
                        .rotate(Vec3Fx::NEG_Z)
                });
                let right = heading.cross(hit.normal).normalize_or_zero();
                let forward = hit.normal.cross(right);
                let along = point_speed.dot(forward);
                // Tyres must oppose gravity that the world adds after this call.
                // Use actual speed for rolling angles, even when parked.
                let predicted = feedback.add_sat(gravity);
                let across = predicted.dot(right);
                let locked = input.handbrake && i >= 2;
                // A tiny excess of spring force can persist below one
                // position unit per tick. Do not turn it into static grip.
                let share = (-gravity.dot(hit.normal))
                    .max(Fx::ZERO)
                    .mul_sat(Fx::ratio(1, 4));
                let tyre_load = if below(point_speed, quiet) {
                    share.min(load)
                } else {
                    load
                };
                push = push.add_sat(self.traction(
                    input,
                    dt,
                    locked,
                    tyre_load,
                    [(forward, predicted.dot(forward)), (right, across)],
                ));
                if !locked {
                    let radians = along
                        .mul_sat(dt)
                        .div_sat(self.radius.max(Fx::ratio(1, 100)));
                    let bits = (i64::from(radians.raw()) * 683_565_275) >> 16;
                    s.spin[i] = s.spin[i].wrapping_sub(bits as u32);
                }
            }
            delta.linear = delta.linear.add_sat(push);
            delta.angular = delta.angular.add_sat(arm.cross(push));
            wheel
        });
        let spin = delta.angular.scale_sat(Fx::ONE.div_sat(inertia));
        velocity.angular = bounded(velocity.angular.add_sat(spin), Fx::from_int(8));
        velocity.linear = bounded(velocity.linear.add_sat(delta.linear), Fx::from_int(90));
        // Cancel the next gravity increment exactly inside the resting dead band.
        let residual = velocity.linear.add_sat(gravity);
        // Only absorb rounding across the road. A larger dead band here
        // would hold a vehicle just beyond its friction or braking limit.
        let tangent = residual.sub_sat(normal.scale_sat(residual.dot(normal)));
        if wheels.iter().all(|s| s.load > Fx::ZERO)
            && below(residual, quiet)
            && below(tangent, Fx(24))
            && below(velocity.angular, quiet)
        {
            velocity.linear = -gravity;
            velocity.angular = Vec3Fx::ZERO;
        }
        w.set_body_velocity(id, velocity).then_some(wheels)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Driver3d {
    /// Signed, negative for reverse.
    pub throttle: Fx,
    /// Signed, positive to turn right.
    pub steer: Fx,
    /// Zero to one, takes priority over throttle.
    pub brake: Fx,
    pub handbrake: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Vehicle3dState {
    /// Rolling angles in wrapping binary turns.
    pub spin: [u32; 4],
}
impl Vehicle3dState {
    pub fn hash_into(&self, h: &mut game::StateHasher) {
        for angle in self.spin {
            h.write_u32(angle);
        }
    }
}

fn steering(i: usize, steer: Fx) -> QuatFx {
    if i >= 2 || steer == Fx::ZERO {
        return QuatFx::IDENTITY;
    }
    let bits = (-i64::from(steer.clamp(-Fx::ONE, Fx::ONE).raw())
        * i64::from(Angle::from_degrees(30).bits()))
        >> 16;
    QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(bits as u32))
}

impl Vehicle3d {
    fn traction(
        &self,
        input: Driver3d,
        dt: Fx,
        locked: bool,
        load: Fx,
        [(forward, along), (right, across)]: [(Vec3Fx, Fx); 2],
    ) -> Vec3Fx {
        let brake = input.brake.clamp(Fx::ZERO, Fx::ONE);
        let limit = self.braking.max(Fx::ZERO).mul_sat(brake).mul_sat(dt);
        let service = (-along).clamp(-limit, limit);
        let drive = if locked {
            // Cover the share the front brakes cannot supply, still
            // subject to the rear contact's own grip circle.
            (-along).mul_sat(Fx::from_int(2)).sub_sat(service)
        } else if brake > Fx::ZERO {
            service
        } else {
            self.engine
                .mul_sat(input.throttle.clamp(-Fx::ONE, Fx::ONE))
                .mul_sat(dt)
        };
        // A locked rear tyre loses directional control, but still drags.
        let lateral = if locked && along.abs() > Fx::ONE {
            (-across).mul_sat(Fx::ratio(1, 8))
        } else {
            -across
        };
        let demand = forward
            .scale_sat(drive)
            .add_sat(right.scale_sat(lateral))
            .scale_sat(Fx::ratio(1, 4));
        let cap = load.mul_sat(self.grip.clamp(Fx::ZERO, Fx::from_int(4)));
        bounded(demand, cap)
    }

    /// Sample at the current chassis pose, including after integration. Axles run along X.
    pub fn wheel_poses(
        &self,
        w: &impl Physics3dBackend,
        id: Body3dId,
        state: &Vehicle3dState,
        steer: Fx,
    ) -> Option<[Pose3; 4]> {
        let pose = w.body_state(id)?.pose;
        let down = pose.rotation.rotate(-Vec3Fx::Y);
        let origins = self
            .mounts
            .map(|m| pose.position.offset(pose.rotation.rotate(m)));
        let extension = w
            .raycast_parallel(origins, down, self.travel.add_sat(self.radius), self.road)
            .map(|hit| {
                hit.filter(|hit| hit.body != id && hit.normal.dot(-down) >= Fx::ratio(1, 2))
                    .map_or(self.travel, |hit| {
                        (hit.distance - self.radius).max(Fx::ZERO)
                    })
            });
        let rotations = wheel_rotations(pose.rotation, state, steer);
        Some(std::array::from_fn(|i| Pose3 {
            position: origins[i].offset(down.scale_sat(extension[i])).rebase(),
            rotation: rotations[i],
        }))
    }

    /// Draw the instant sampled by drive or suspend without another query.
    /// Use the chassis pose from that call, before the world advances.
    pub fn poses_from_contacts(
        &self,
        pose: Pose3,
        contacts: &[Wheel3d; 4],
        state: &Vehicle3dState,
        steer: Fx,
    ) -> [Pose3; 4] {
        let down = pose.rotation.rotate(-Vec3Fx::Y);
        let rotations = wheel_rotations(pose.rotation, state, steer);
        std::array::from_fn(|i| {
            let origin = pose.position.offset(pose.rotation.rotate(self.mounts[i]));
            Pose3 {
                position: origin
                    .offset(down.scale_sat(contacts[i].extension))
                    .rebase(),
                rotation: rotations[i],
            }
        })
    }
}

fn wheel_rotations(rotation: QuatFx, state: &Vehicle3dState, steer: Fx) -> [QuatFx; 4] {
    let mut out = [QuatFx::IDENTITY; 4];
    for first in [0, 2] {
        let axle = rotation.mul(steering(first, steer));
        let roll = |bits| axle.mul(QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_bits(bits)));
        out[first] = roll(state.spin[first]);
        out[first + 1] = if state.spin[first] == state.spin[first + 1] {
            out[first]
        } else {
            roll(state.spin[first + 1])
        };
    }
    out
}

impl Vehicle3d {
    /// A unit mass chassis for the default wheels. Reserve layer bit 2 for cars and bit 1 for roads.
    pub fn add_chassis(w: &mut impl Physics3dBackend, pose: Pose3) -> Option<Body3dId> {
        use crate::{Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d};
        let body = w.add_body(Body3dDef {
            kind: BodyKind3d::Dynamic {
                mass: Fx::ONE,
                ccd: true,
                can_sleep: false,
            },
            pose,
            velocity: Velocity3::default(),
        });
        if w.add_collider(Collider3dDef {
            body,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(geom3d::Convex3::Box3 {
                half_extents: Vec3Fx::new(Fx::ratio(4, 5), Fx::ratio(1, 5), Fx::ratio(7, 4)),
            }),
            filter: CollisionFilter {
                layers: 2,
                mask: u32::MAX,
            },
            friction: Fx::ratio(1, 2),
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .is_none()
        {
            w.remove_body(body);
            return None;
        }
        Some(body)
    }
}

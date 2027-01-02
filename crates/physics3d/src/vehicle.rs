//! Four ray wheels on one dynamic chassis. Local forward is -Z.
//! All forces are per unit chassis mass, with equal static weight shares.
use crate::{Body3dId, CollisionFilter, Physics3dBackend, Velocity3};
use fixed::{Fx, Vec3Fx};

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

fn bounded(v: Vec3Fx, max: Fx) -> Vec3Fx {
    if v.length() > max {
        v.normalize_or_zero().scale_sat(max)
    } else {
        v
    }
}

impl Vehicle3d {
    /// Apply suspension only before the world step. Returns None for a missing body.
    pub fn suspend(&self, w: &mut impl Physics3dBackend, id: Body3dId) -> Option<[Wheel3d; 4]> {
        let body = w.body_state(id)?;
        let pose = body.pose;
        let up = pose.rotation.rotate(Vec3Fx::Y);
        let dt = Fx::ONE.div_sat(Fx::from_int(w.config().tick_hz as i32));
        let gravity = w.config().gravity.scale_sat(dt);
        let mut velocity = body.velocity;
        velocity.linear = bounded(velocity.linear, Fx::from_int(90));
        // Leave enough stroke for a landing even after a long free fall.
        let fall = Fx::from_int(16).min(self.travel.div_sat(dt).mul_sat(Fx::ratio(2, 3)));
        velocity.linear.y = velocity.linear.y.max(-fall);
        velocity.angular = bounded(velocity.angular, Fx::from_int(8));
        let mut delta = Velocity3::default();
        let reach = self.travel.add_sat(self.radius);
        let wheels = self.mounts.map(|mount| {
            let arm = pose.rotation.rotate(mount);
            let mut wheel = Wheel3d {
                extension: self.travel,
                ..Wheel3d::default()
            };
            let Some(hit) = w.raycast(pose.position.offset(arm), -up, reach, self.road) else {
                return wheel;
            };
            if hit.body == id || hit.normal.dot(up) < Fx::ratio(1, 2) {
                return wheel;
            }
            let point_speed = velocity.linear.add_sat(velocity.angular.cross(arm));
            let speed = point_speed.dot(hit.normal);
            let compression = reach - hit.distance;
            let spring = self.spring.mul_sat(compression);
            let impulse = spring.sub_sat(self.damping.mul_sat(speed)).mul_sat(dt);
            // A unilateral bump stop removes inward speed near the end of travel.
            let extension = (self.travel - compression).max(Fx::ZERO);
            let stop = (-speed).sub_sat(extension.mul_sat(Fx::ratio(1, 2)).div_sat(dt));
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
            let push = hit.normal.scale_sat(load);
            delta.linear = delta.linear.add_sat(push);
            delta.angular = delta.angular.add_sat(arm.cross(push));
            wheel
        });
        let spin = delta
            .angular
            .scale_sat(Fx::ONE.div_sat(self.inertia.max(Fx::ratio(1, 4))));
        velocity.angular = bounded(velocity.angular.add_sat(spin), Fx::from_int(8));
        velocity.linear = bounded(velocity.linear.add_sat(delta.linear), Fx::from_int(90));
        // Cancel the next gravity increment exactly inside the resting dead band.
        let quiet = Fx::ratio(1, 200);
        if wheels.iter().all(|s| s.load > Fx::ZERO)
            && velocity.linear.add_sat(gravity).length() < quiet
            && velocity.angular.length() < quiet
        {
            velocity.linear = -gravity;
            velocity.angular = Vec3Fx::ZERO;
        }
        w.set_body_velocity(id, velocity).then_some(wheels)
    }
}

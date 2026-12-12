//! PF-2: from `fixed` revision 2 the contact solve treats `Velocity::angular` as turns per second,
//! as the integrator does, so a ball rolling under friction travels `tau r` per turn.

use physics::*;
use std::sync::Arc;

const RADIUS: Fx = Fx(32_768);
/// `2 pi` in Q16.16.
const TAU: i64 = 411_775;

fn pose(x: Fx, y: Fx) -> Pose {
    Pose {
        position: WorldPos::from_units(x, y),
        ..Pose::default()
    }
}

fn collider(id: u64, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material {
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
            },
            kind: ColliderKind::Solid,
        },
    )
}

/// A static floor whose top is y = 0 (ID 1) and a ball of radius 1/2 resting on it (ID 2), spinning
/// clockwise at one turn per second with no linear speed.
fn scene() -> Vec<PhysicsCommand> {
    vec![
        PhysicsCommand::InsertBody(
            BodyId(1),
            BodyDef {
                kind: BodyKind::Static,
                pose: pose(Fx::ZERO, Fx::from_int(-1)),
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertBody(
            BodyId(2),
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    // A solid disc: m r^2 / 2.
                    inertia: Fx::ratio(1, 8),
                    ccd: false,
                    can_sleep: false,
                },
                pose: pose(Fx::ZERO, RADIUS),
                velocity: Velocity {
                    linear: Vec2Fx::ZERO,
                    angular: Fx::from_int(-1),
                },
            },
        ),
        collider(
            1,
            ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx::from_int(50), Fx::ONE),
            },
        ),
        collider(2, ConvexShape::Circle { radius: RADIUS }),
    ]
}

/// The ball's x (raw), unwrapped rotation (raw `Angle` units, 2^32 per turn), x speed and angular
/// speed after each of `ticks` ticks.
fn run(id: BackendId, ticks: usize) -> Vec<(i64, i64, i32, i32)> {
    let mut world = PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        id,
        PhysicsConfig::default(),
    )
    .unwrap();
    let mut turned = 0i64;
    let mut last = 0u32;
    let mut out = Vec::new();
    for tick in 0..ticks {
        let commands = if tick == 0 { scene() } else { Vec::new() };
        world.step(&commands).unwrap();
        let ball = world.body(BodyId(2)).unwrap();
        turned += i64::from(ball.pose.rotation.0.wrapping_sub(last) as i32);
        last = ball.pose.rotation.0;
        let x = world.config().relative_raw(ball.pose.position).unwrap()[0];
        out.push((
            x,
            turned,
            ball.velocity.linear.x.raw(),
            ball.velocity.angular.raw(),
        ));
    }
    out
}

/// The distance a ball of radius 1/2 rolls for `turned` raw angle units: `-turned tau r / 2^32`.
fn rolled(turned: i64) -> i64 {
    -((i128::from(turned) * i128::from(TAU) * i128::from(RADIUS.raw())) >> 48) as i64
}

#[test]
fn a_rolling_ball_travels_tau_r_per_turn() {
    let ticks = run(fixed_backend_id_latest(), 120);
    let (x0, turned0, _, _) = ticks[59];
    let (x1, turned1, speed, spin) = ticks[119];
    let travel = x1 - x0;
    let expected = rolled(turned1 - turned0);
    assert!(travel > 0, "the ball rolls forward");
    assert!(
        (travel - expected).abs() * 100 <= expected.abs(),
        "travel {travel} against {expected} for its turning"
    );
    // Rolling without slipping: v = -tau w r.
    let surface = (-(i64::from(spin) * TAU * i64::from(RADIUS.raw()))) >> 32;
    assert!(
        (i64::from(speed) - surface).abs() <= 64,
        "speed {speed} against surface speed {surface}"
    );
}

#[test]
fn revision_one_keeps_radians_in_the_contact_solve() {
    let ticks = run(fixed_backend_id(), 120);
    let (x0, turned0, _, _) = ticks[59];
    let (x1, turned1, speed, spin) = ticks[119];
    // Revision 1's recorded figures: the ball turns about six times further than it travels.
    assert_eq!((x1, speed, spin), (20_140, 9_426, -18_872));
    assert!((x1 - x0) * 6 < rolled(turned1 - turned0));
}

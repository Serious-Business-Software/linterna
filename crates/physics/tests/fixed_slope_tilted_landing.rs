//! PF-3: a frictionless unit box landing slightly tilted on a slope settles flat on `fixed`
//! revision 2, on a one-sided chain and on a rotated static box ramp alike. Revision 1 rocks it on
//! its corners; PF-2's turns-per-second contact solve is the fix.

use physics::*;
use std::sync::Arc;

/// About atan(1 / 2), in turns.
const TILT: Angle = Angle(316_933_406);
/// One degree in raw `Angle` units.
const DEGREE: i32 = 11_930_464;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn half() -> Fx {
    Fx::ratio(1, 2)
}

fn solid(owner: u64, shape: ColliderShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(owner),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape,
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn body(id: u64, kind: BodyKind, position: Vec2Fx, rotation: Angle) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: WorldPos::from_units(position.x, position.y),
                rotation,
            },
            velocity: Velocity::default(),
        },
    )
}

/// A unit box (ID 1, mass and inertia 1) at `TILT`, half a unit off the slope line through the
/// origin along its own normal, over a slope turned `turn` raw from `TILT` (ID 2): a one-sided
/// one-segment chain, or a static box ramp whose top face is that line.
fn scene(turn: i32, ramp: bool) -> Vec<PhysicsCommand> {
    let slope = Angle(TILT.0.wrapping_add(turn as u32));
    let (sin, cos) = sin_cos(TILT);
    let (slope_sin, slope_cos) = sin_cos(slope);
    let dynamic = BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: true,
    };
    let start = Vec2Fx::new(sin.neg().mul(half()), cos.mul(half()));
    let along = |d: i32| Vec2Fx::new(slope_cos.mul(units(d)), slope_sin.mul(units(d)));
    let (ground, shape) = if ramp {
        let centre = Vec2Fx::new(slope_sin, slope_cos.neg());
        let ramp = ConvexShape::Box {
            half_extents: Vec2Fx::new(units(20), Fx::ONE),
        };
        (
            body(2, BodyKind::Static, centre, slope),
            ColliderShape::Convex(ramp),
        )
    } else {
        let chain = ChainShape {
            points: Arc::from(vec![along(12), along(-12)]),
            closed: false,
            ghost: [None, None],
            sided: Sidedness::One,
            first_segment: 0,
        };
        (
            body(2, BodyKind::Static, Vec2Fx::ZERO, Angle(0)),
            ColliderShape::Chain(chain),
        )
    };
    let square = ConvexShape::Box {
        half_extents: Vec2Fx::new(half(), half()),
    };
    vec![
        body(1, dynamic, start, TILT),
        ground,
        solid(1, ColliderShape::Convex(square)),
        solid(2, shape),
    ]
}

/// Per tick after the setup tick: angular speed, velocity across the slope and tilt from it, raw.
fn run(id: BackendId, turn: i32, ramp: bool, ticks: u32) -> Vec<(i32, i32, i32)> {
    let config = PhysicsConfig::default();
    let mut world = PhysicsWorld::new(Arc::new(FixedFactory::default()), id, config).unwrap();
    world.step(&scene(turn, ramp)).unwrap();
    let slope = Angle(TILT.0.wrapping_add(turn as u32));
    let (sin, cos) = sin_cos(slope);
    (0..ticks)
        .map(|_| {
            world.step(&[]).unwrap();
            let state = world.body(BodyId(1)).unwrap();
            let velocity = state.velocity.linear;
            let across = velocity.x.mul(sin.neg()).add(velocity.y.mul(cos));
            let tilt = state.pose.rotation.0.wrapping_sub(slope.0) as i32;
            (state.velocity.angular.raw(), across.raw(), tilt)
        })
        .collect()
}

/// Peaks over ticks `from..=to` (1-based, after the setup tick).
fn peaks(ticks: &[(i32, i32, i32)], from: usize, to: usize) -> (i32, i32, i32) {
    ticks[from - 1..to].iter().fold((0, 0, 0), |peak, tick| {
        (
            peak.0.max(tick.0.abs()),
            peak.1.max(tick.1.abs()),
            peak.2.max(tick.2.abs()),
        )
    })
}

#[test]
fn a_box_landing_tilted_on_a_slope_settles_flat() {
    for ramp in [false, true] {
        for turn in [
            DEGREE / 100,
            -DEGREE / 100,
            DEGREE / 10,
            -DEGREE / 10,
            DEGREE,
            -DEGREE,
        ] {
            let ticks = run(fixed_backend_id_latest(), turn, ramp, 120);
            let case = format!("ramp {ramp}, slope turned {turn} raw");
            // Within a degree, the box only has to tip flat once: no rocking after it lands.
            let (spin, across, tilt) = peaks(&ticks, 3, 50);
            if turn.abs() < DEGREE {
                assert!(spin <= 16, "{case}: angular speed {spin} raw");
                assert!(across <= 16, "{case}: across the slope {across} raw");
                assert!(tilt <= DEGREE / 16, "{case}: tilt {tilt} raw");
            } else {
                assert!(spin <= 4_000, "{case}: angular speed {spin} raw");
                assert!(across <= 12_000, "{case}: across the slope {across} raw");
                assert!(tilt <= DEGREE, "{case}: tilt {tilt} raw");
            }
            // Settled: flat on the slope, sliding along it, from tick 20 on.
            let (spin, across, tilt) = peaks(&ticks, 20, 120);
            assert!(spin <= 4, "{case}: still turning at {spin} raw");
            assert!(across <= 8, "{case}: still bouncing at {across} raw");
            assert!(tilt <= DEGREE / 16, "{case}: resting tilt {tilt} raw");
        }
    }
}

#[test]
fn revision_one_keeps_its_recorded_rocking() {
    // The queued bug's figures over ticks 3 to 50 with the slope turned 0.01 degree.
    let chain = peaks(&run(fixed_backend_id(), DEGREE / 100, false, 50), 3, 50);
    assert_eq!((chain.0, chain.1), (8_815, 12_930));
    assert!(chain.2 > DEGREE * 8 / 10, "tilt {} raw", chain.2);
}

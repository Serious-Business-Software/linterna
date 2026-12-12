//! Test 18 of the shapes and maps contract: on the fixed backend, one-sided chains with ghost
//! vertices hold a settling stack until it sleeps, and boxes slide down a chained slope and across
//! stitched filled shapes with no velocity spike at the seams (fixed rule 5).

use physics::keyed::STREAM_BODY;
use physics::shapes::{ShapeColliderSettings, ShapePolicy, shape_colliders};
use physics::*;
use std::sync::Arc;
use world::shapes::*;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(units(x), units(y))
}

fn half() -> Fx {
    Fx::ONE.div(units(2))
}

fn backend() -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &PhysicsConfig::default()).unwrap()
}

fn solid(owner: BodyId, shape: ColliderShape, friction: Fx) -> ColliderDef {
    ColliderDef {
        body: owner,
        local_pose: LocalPose::default(),
        shape,
        filter: CollisionFilter::ALL,
        material: Material {
            friction,
            restitution: Fx::ZERO,
        },
        kind: ColliderKind::Solid,
    }
}

fn one_sided(points: Vec<Vec2Fx>, closed: bool) -> ColliderShape {
    ColliderShape::Chain(ChainShape {
        points: Arc::from(points),
        closed,
        ghost: [None, None],
        sided: Sidedness::One,
        first_segment: 0,
    })
}

fn ground(id: BodyId) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        id,
        BodyDef {
            kind: BodyKind::Static,
            pose: Pose::default(),
            velocity: Velocity::default(),
        },
    )
}

/// A dynamic unit box (`id` for the body and its collider) at `position` turned by `rotation`.
fn unit_box(id: u64, position: Vec2Fx, rotation: Angle, friction: Fx) -> [PhysicsCommand; 2] {
    let body = BodyId(id);
    [
        PhysicsCommand::InsertBody(
            body,
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: true,
                },
                pose: Pose {
                    position: WorldPos::from_units(position.x, position.y),
                    rotation,
                },
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            solid(
                body,
                ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(half(), half()),
                }),
                friction,
            ),
        ),
    ]
}

fn offset(world: &dyn PhysicsBackend, id: u64) -> Vec2Fx {
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    origin.delta_to(world.body(BodyId(id)).unwrap().pose.position)
}

/// The turn from `expected`, in raw `Angle` units either way.
fn turn(world: &dyn PhysicsBackend, id: u64, expected: Angle) -> u32 {
    let raw = world.body(BodyId(id)).unwrap().pose.rotation.0;
    (raw.wrapping_sub(expected.0) as i32).unsigned_abs()
}

/// About one degree.
const DEGREE: u32 = u32::MAX / 360;

struct Policy;

impl ShapePolicy for Policy {
    fn collider(&self, _: ShapeClass, _: ShapeFlags) -> Option<ShapeColliderSettings> {
        Some(ShapeColliderSettings {
            filter: CollisionFilter::ALL,
            material: Material::default(),
        })
    }
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    let at = |x: i32, y: i32| WorldPos::from_units(units(x), units(y));
    let outer = vec![at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)];
    let geometry = WorldGeometry::Filled {
        outer,
        holes: vec![],
    };
    Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 0, geometry).unwrap()
}

#[test]
fn chain_contacts_settle_bodies_across_seams() {
    // A five-box stack on a closed one-sided loop, an island whose top is four segments with a
    // seam under the stack, settles in its column, level, and sleeps within the stack scene's
    // three-second bound.
    let mut world = backend();
    let island = vec![
        v(-4, -2),
        v(4, -2),
        v(4, 0),
        v(2, 0),
        v(0, 0),
        v(-2, 0),
        v(-4, 0),
    ];
    let mut setup = vec![
        ground(BodyId(100)),
        PhysicsCommand::InsertCollider(
            ColliderId(100),
            solid(BodyId(100), one_sided(island, true), half()),
        ),
    ];
    for i in 0..5 {
        let y = half().add(units(i)).add(Fx(i * 64));
        let at = Vec2Fx::new(Fx::ONE.div(units(8)), y);
        setup.extend(unit_box(i as u64 + 1, at, Angle(0), half()));
    }
    // The ground's IDs go after the boxes' (the high-water rule).
    setup.rotate_left(2);
    world
        .step(&setup)
        .expect("the fixed backend accepts one-sided chains");
    let mut slept = None;
    for tick in 1..180 {
        world.step(&[]).unwrap();
        if slept.is_none() && (1..=5).all(|id| world.body(BodyId(id)).unwrap().sleeping) {
            slept = Some(tick);
        }
    }
    assert!(slept.is_some(), "the stack never slept on the chain");
    for id in 1..=5u64 {
        let at = offset(world.as_ref(), id);
        let column = at.x.sub(Fx::ONE.div(units(8))).abs();
        assert!(
            column < Fx::ONE.div(units(16)),
            "box {id} drifted to {at:?}"
        );
        let expected = half().add(units(id as i32 - 1));
        assert!(
            at.y.sub(expected).abs() < Fx::ONE.div(units(16)),
            "box {id} at {at:?}"
        );
        assert!(
            turn(world.as_ref(), id, Angle(0)) < DEGREE,
            "box {id} tipped"
        );
    }

    // A frictionless box slides down a one-sided slope of six two-unit segments: every tick it
    // speeds up by about g sin(slope) dt and keeps its velocity along the slope, with no kick at a
    // seam. The slope runs along the same (cos, sin) that turns the box, so the box lands flat
    // (a box landing tilted rocks on any fixed-solver slope, seams or not).
    let mut world = backend();
    let tilt = Angle(316_933_406); // about atan(1 / 2) in turns
    let (sin, cos) = sin_cos(tilt);
    let along = |d: i32| Vec2Fx::new(cos.mul(units(d)), sin.mul(units(d)));
    let slope: Vec<Vec2Fx> = (0..=6).rev().map(|k| along(2 * k)).collect();
    // Half a unit off the slope, ten units up it, along its normal (-sin, cos).
    let start = along(10).add(Vec2Fx::new(sin.neg().div(units(2)), cos.div(units(2))));
    let mut setup = unit_box(1, start, tilt, Fx::ZERO).to_vec();
    setup.extend([
        ground(BodyId(100)),
        PhysicsCommand::InsertCollider(
            ColliderId(100),
            solid(BodyId(100), one_sided(slope, false), Fx::ZERO),
        ),
    ]);
    world.step(&setup).unwrap();
    // g sin(slope) dt with g = 10 and 60 ticks per second.
    let gain = i64::from(sin.raw()) * 10 / 60;
    let distance = |world: &dyn PhysicsBackend| {
        let at = offset(world, 1);
        at.x.mul(cos).add(at.y.mul(sin))
    };
    let (mut speed, mut seams) = (0, 0);
    let mut last = distance(world.as_ref());
    for tick in 0..120 {
        world.step(&[]).unwrap();
        let body = world.body(BodyId(1)).unwrap();
        let now_at = distance(world.as_ref());
        if now_at < units(1) {
            break;
        }
        seams += usize::from(now_at.raw() / (2 * 65_536) != last.raw() / (2 * 65_536));
        last = now_at;
        let velocity = body.velocity.linear;
        let now = i64::from(velocity.length().raw());
        if tick > 2 {
            let change = now - speed;
            assert!(
                (gain * 3 / 4..=gain * 5 / 4).contains(&change),
                "tick {tick}: speed changed by {change} raw, expected about {gain}"
            );
        }
        speed = now;
        let across = velocity.x.mul(sin.neg()).add(velocity.y.mul(cos));
        assert!(
            across.abs() < Fx::ONE.div(units(64)),
            "tick {tick}: left the slope at {across:?}"
        );
        assert!(
            turn(world.as_ref(), 1, tilt) < DEGREE / 8,
            "tick {tick}: tipped"
        );
    }
    assert!(seams >= 2, "the box crossed only {seams} seams");

    // Stitched filled shapes: two abutting slabs on `STREAM_BODY` drop their shared edge, and a
    // frictionless box slides across the seam at constant speed without a bump.
    let mut layer = ShapeLayer::new();
    let (left, _) = layer.insert(rect(0, -2, 4, 0)).unwrap();
    let (right, _) = layer.insert(rect(4, -2, 8, 0)).unwrap();
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let mut setup = vec![ground(STREAM_BODY)];
    for id in [left, right] {
        let colliders = shape_colliders(0, &layer, id, &Policy, origin).unwrap();
        setup.extend(
            colliders
                .into_iter()
                .map(|(id, def)| PhysicsCommand::InsertCollider(id, def)),
        );
    }
    setup.extend(unit_box(
        1,
        Vec2Fx::new(units(2), half()),
        Angle(0),
        Fx::ZERO,
    ));
    let mut world = backend();
    world.step(&setup).unwrap();
    for _ in 0..10 {
        world.step(&[]).unwrap();
    }
    let push = Velocity {
        linear: v(3, 0),
        angular: Fx::ZERO,
    };
    world
        .step(&[PhysicsCommand::SetVelocity(BodyId(1), push)])
        .unwrap();
    for tick in 0..60 {
        world.step(&[]).unwrap();
        let body = world.body(BodyId(1)).unwrap();
        let velocity = body.velocity.linear;
        assert!(
            velocity.x.sub(units(3)).abs() < Fx::ONE.div(units(64)),
            "tick {tick}: {velocity:?}"
        );
        assert!(
            velocity.y.abs() < Fx::ONE.div(units(16)),
            "tick {tick}: {velocity:?}"
        );
        let y = offset(world.as_ref(), 1).y;
        assert!(
            y.sub(half()).abs() < Fx::ONE.div(units(32)),
            "tick {tick}: {y:?}"
        );
    }
    assert!(
        offset(world.as_ref(), 1).x > units(5),
        "never crossed the seam"
    );
}

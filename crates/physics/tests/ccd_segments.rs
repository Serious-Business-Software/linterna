//! Test 20: CCD treats edges and chains as thin solids. With no character in the scene, a bullet
//! moving 2 units per tick never tunnels through a one-segment wall, a one-sided wall still lets
//! it pass from behind, a spinning CCD box stops turning before it sweeps through a segment, and a
//! grazing approach that exhausts the cast's step budget holds the bullet short of the surface.

use physics::*;
use std::sync::Arc;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(units(x), units(y))
}

fn backend() -> Box<dyn PhysicsBackend> {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &config).unwrap()
}

fn body(id: u64, kind: BodyKind, at: Vec2Fx, linear: Vec2Fx, angular: Fx) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: WorldPos::from_units(at.x, at.y),
                rotation: Angle(0),
            },
            velocity: Velocity { linear, angular },
        },
    )
}

fn bullet() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: true,
        can_sleep: false,
    }
}

fn collider(id: u64, owner: u64, shape: ColliderShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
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

fn edge(a: Vec2Fx, b: Vec2Fx) -> ColliderShape {
    ColliderShape::Edge(EdgeShape {
        a,
        b,
        ghost: [None, None],
        sided: Sidedness::Two,
    })
}

/// A one-sided vertical wall at `x` from `top` down to `bottom`, facing -x.
fn wall(x: i32, top: i32, bottom: i32) -> ColliderShape {
    ColliderShape::Chain(ChainShape {
        points: Arc::from(vec![v(x, top), v(x, bottom)]),
        closed: false,
        ghost: [None, None],
        sided: Sidedness::One,
        first_segment: 0,
    })
}

fn circle(radius: Fx) -> ColliderShape {
    ColliderShape::Convex(ConvexShape::Circle { radius })
}

fn position(world: &dyn PhysicsBackend, id: u64) -> Vec2Fx {
    WorldPos::from_units(Fx::ZERO, Fx::ZERO).delta_to(world.body(BodyId(id)).unwrap().pose.position)
}

#[test]
fn ccd_stops_at_thin_segments() {
    // Bullets of radius 1/8 at 120 units per second (2 units per tick), starting 0.9 units from
    // x = 0 so their tick positions (2.9, 4.9, ..., 10.9) step straight over the walls at x = 10.
    let radius = Fx::ONE.div(units(8));
    let start = Fx(58_982);
    let mut world = backend();
    world
        .step(&[
            body(
                1,
                bullet(),
                Vec2Fx::new(start, units(0)),
                v(120, 0),
                Fx::ZERO,
            ),
            body(
                2,
                bullet(),
                Vec2Fx::new(start, units(20)),
                v(120, 0),
                Fx::ZERO,
            ),
            body(
                3,
                bullet(),
                Vec2Fx::new(units(20).sub(start), units(40)),
                v(-120, 0),
                Fx::ZERO,
            ),
            body(100, BodyKind::Static, v(0, 0), Vec2Fx::ZERO, Fx::ZERO),
            collider(1, 1, circle(radius)),
            collider(2, 2, circle(radius)),
            collider(3, 3, circle(radius)),
            // A two-sided edge, a one-sided wall met from its front, and one met from behind.
            collider(100, 100, edge(v(10, -4), v(10, 4))),
            collider(101, 100, wall(10, 24, 16)),
            collider(102, 100, wall(10, 44, 36)),
        ])
        .unwrap();
    let limit = units(10).sub(radius).add(Fx(64));
    let mut clamped = Vec::new();
    for tick in 0..10 {
        let result = world.step(&[]).unwrap();
        clamped.extend(result.ccd_clamped);
        for id in [1, 2] {
            let x = position(world.as_ref(), id).x;
            assert!(x <= limit, "tick {tick}: bullet {id} tunneled to {x:?}");
        }
    }
    for id in [1, 2] {
        assert!(
            clamped.contains(&BodyId(id)),
            "bullet {id} was never clamped"
        );
        let body = world.body(BodyId(id)).unwrap();
        assert!(
            body.velocity.linear.x <= Fx::ZERO,
            "bullet {id} still closing"
        );
        assert!(
            position(world.as_ref(), id).x > units(9),
            "bullet {id} stopped early"
        );
    }
    // From behind, the one-sided wall is not there: the bullet keeps its speed.
    assert!(!clamped.contains(&BodyId(3)));
    assert!(position(world.as_ref(), 3).x < Fx::ZERO);
    assert_eq!(world.body(BodyId(3)).unwrap().velocity.linear, v(-120, 0));

    // Angular sweep: a thin CCD box 3 units long spinning a quarter turn per tick under a segment
    // ceiling at y = 1 stops turning before a corner passes the ceiling.
    let mut world = backend();
    let half = Vec2Fx::new(Fx(98_304), Fx(4_096));
    world
        .step(&[
            body(1, bullet(), v(0, 0), Vec2Fx::ZERO, units(15)),
            body(100, BodyKind::Static, v(0, 0), Vec2Fx::ZERO, Fx::ZERO),
            collider(
                1,
                1,
                ColliderShape::Convex(ConvexShape::Box { half_extents: half }),
            ),
            collider(100, 100, edge(v(-4, 1), v(4, 1))),
        ])
        .unwrap();
    let result = world.step(&[]).unwrap();
    assert_eq!(result.ccd_clamped, vec![BodyId(1)]);
    let rotation = world.body(BodyId(1)).unwrap().pose.rotation;
    assert_ne!(rotation, Angle(1 << 30), "the box turned straight through");
    // The highest corner: |sin| * half.x + |cos| * half.y stays under the ceiling.
    let (sin, cos) = sin_cos(rotation);
    let reach = sin.abs().mul(half.x).add(cos.abs().mul(half.y));
    assert!(reach <= Fx::ONE.add(Fx(64)), "corner at {reach:?}");
    assert!(
        reach > Fx::ONE.sub(Fx::ONE.div(units(8))),
        "stopped early at {reach:?}"
    );

    // Budget exhaustion: a bullet of radius 1/16 grazing down onto a long floor at a one percent
    // slope (60 units right and 0.6 down per tick, with the exact impact halfway). Conservative
    // advancement closes about one percent of the gap per step, so the step budget runs out; the
    // cast still reports a safe hit and the bullet never passes the floor.
    let radius = Fx::ONE.div(units(16));
    // The insert batch is the first tick, so the bullet meets the floor during it.
    let mut world = backend();
    let result = world
        .step(&[
            body(
                1,
                bullet(),
                Vec2Fx::new(Fx::ZERO, Fx(19_661).add(radius)),
                Vec2Fx::new(units(3_600), units(-36)),
                Fx::ZERO,
            ),
            body(100, BodyKind::Static, v(0, 0), Vec2Fx::ZERO, Fx::ZERO),
            collider(1, 1, circle(radius)),
            collider(100, 100, edge(v(-8, 0), v(120, 0))),
        ])
        .unwrap();
    assert_eq!(result.ccd_clamped, vec![BodyId(1)]);
    let at = position(world.as_ref(), 1);
    assert!(at.y >= radius.sub(Fx(64)), "passed the floor: {at:?}");
    assert!(at.x > Fx::ZERO && at.x < units(30), "{at:?}");
    for tick in 0..2 {
        world.step(&[]).unwrap();
        let at = position(world.as_ref(), 1);
        assert!(
            at.y >= radius.sub(Fx(64)),
            "tick {tick}: passed the floor: {at:?}"
        );
    }
}
